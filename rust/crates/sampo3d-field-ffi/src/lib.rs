// SPDX-License-Identifier: MPL-2.0
//! Photo to 3D's shared half through UniFFI (VK-14), for the Swift `Sampo3DField` product and
//! forge-ios's trial harness (h3ckman/forge-ios#409): a triplane (a manifest and its sidecar, or
//! TripoSR-shaped numbers straight from the model) and a decoder in, or a ready grid in; a
//! closed, printable mesh and its report out. Files cross as their bytes, so the platform reads
//! them however it likes; meshes cross as flat arrays (three `f32` per position, three `u32`
//! per triangle).
//!
//! No panic crosses the boundary: each call catches one and returns it as an error.
//!
//! UniFFI copies what crosses it, so the host's own memory (a model's output, borrowed rather
//! than copied, h3ckman/sampo-3d#94) crosses a small C interface instead, [`c`], on the
//! renderer's GPU context. Both call the same meshing below.
#![deny(unsafe_code)]

pub mod c;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use sampo3d_field::{
    BaseCut, DecodeOptions, Decoder, FieldError, FieldGrid, FieldGridView, GpuDecoder, PlaneAxes,
    Precision, PrintOptions, Triplane, TriplaneView, decode, printable,
};

uniffi::setup_scaffolding!();

/// A triplane to decode.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum FieldTriplane {
    /// A `sampo3d-triplane` manifest's JSON and its safetensors sidecar's bytes.
    Manifest { json: String, sidecar: Vec<u8> },
    /// The numbers, `[3, channels, rows, columns]`, with TripoSR's planes ((x, y), (x, z),
    /// (y, z)) over −radius..radius: what the model's platform layer hands over.
    Values {
        channels: u32,
        rows: u32,
        columns: u32,
        values: Vec<f32>,
        radius: f32,
    },
}

/// Which decoder runs.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldDecoderChoice {
    /// The GPU (16-bit where it can), or the CPU where there's no usable GPU; the report says
    /// which ran.
    Automatic,
    /// The GPU at 32 bits; an error where there's none.
    Gpu,
    /// The GPU at 16 bits; an error where it can't.
    GpuHalf,
    /// The CPU reference.
    Cpu,
}

/// How to mesh and make printable.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq)]
pub struct FieldMeshOptions {
    /// Grid points per side; `None` for the decoder's own (TripoSR: 256). Ignored for a grid.
    pub resolution: Option<u32>,
    /// The density at the surface; `None` for the decoder's or the grid's own (TripoSR: 25).
    pub iso_level: Option<f32>,
    /// The printed height, in millimeters.
    pub height_mm: f64,
    /// Cut a flat base where the mesh's lowest flat region is (else 1 % up).
    pub flat_base: bool,
    /// Which decoder runs. Ignored for a grid.
    pub decoder: FieldDecoderChoice,
    /// The most memory the decode may take, in bytes, checked before anything is allocated;
    /// `None` for no limit. The host sets it from what the device can spare.
    pub memory_budget: Option<u64>,
}

/// The printable mesh and what made it.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct FieldMeshResult {
    /// x, y, z per position: millimeters, Z up, centered on the bed's origin, standing on Z = 0.
    pub positions: Vec<f32>,
    /// Three per triangle, counter-clockwise seen from outside.
    pub indices: Vec<u32>,
    /// Closed, manifold and consistently oriented.
    pub closed: bool,
    /// Triangles in the result.
    pub triangle_count: u64,
    /// The result's bounds: min x, y, z then max x, y, z, in millimeters.
    pub bounds: Vec<f32>,
    /// Triangles the surface extraction made, before repair and the base cut.
    pub extracted_triangles: u64,
    /// Holes the repair closed (0 for a surface that came out closed).
    pub filled_holes: u64,
    /// What decoded the grid: the GPU's name with "16-bit" or "32-bit", "CPU", or "grid" when
    /// one was handed over.
    pub decoder: String,
    /// Grid points per side.
    pub resolution: u32,
    /// Milliseconds decoding the grid (0 when one was handed over).
    pub decode_ms: f64,
    /// Milliseconds extracting the surface.
    pub extract_ms: f64,
    /// Milliseconds repairing, scaling and cutting the base.
    pub printable_ms: f64,
}

/// Why nothing was made.
#[derive(uniffi::Error, Clone, Debug, PartialEq)]
pub enum FieldMeshError {
    /// An input isn't readable or doesn't fit the others (a manifest, a sidecar, a shape, a
    /// radius).
    BadInput { reason: String },
    /// An option isn't usable (a resolution under 2, a height that isn't positive, no iso level
    /// anywhere).
    BadOption { reason: String },
    /// The field never crosses its iso level, so there's no surface.
    NoSurface,
    /// The GPU was asked for and couldn't be used, or failed.
    Gpu { reason: String },
    /// The decode would take more memory than `memory_budget` allows; nothing was allocated.
    OverMemoryBudget { needed: u64, budget: u64 },
    /// The core panicked; a bug in the core, never in the input.
    Panicked { reason: String },
}

impl std::fmt::Display for FieldMeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FieldMeshError::BadInput { reason } => write!(f, "bad input: {reason}"),
            FieldMeshError::BadOption { reason } => write!(f, "bad option: {reason}"),
            FieldMeshError::NoSurface => write!(f, "the field never crosses its iso level"),
            FieldMeshError::Gpu { reason } => write!(f, "GPU: {reason}"),
            FieldMeshError::OverMemoryBudget { needed, budget } => write!(
                f,
                "needs {needed} bytes of memory at its peak, over the budget of {budget}"
            ),
            FieldMeshError::Panicked { reason } => write!(f, "the core panicked: {reason}"),
        }
    }
}

impl std::error::Error for FieldMeshError {}

impl From<FieldError> for FieldMeshError {
    fn from(e: FieldError) -> FieldMeshError {
        match e {
            FieldError::Manifest(r)
            | FieldError::Sidecar(r)
            | FieldError::Mismatch(r)
            | FieldError::Io(r)
            | FieldError::HostBuffer(r) => FieldMeshError::BadInput { reason: r },
            FieldError::BadOption(r) => FieldMeshError::BadOption { reason: r },
            FieldError::NoSurface => FieldMeshError::NoSurface,
            FieldError::Gpu(r) => FieldMeshError::Gpu { reason: r },
            FieldError::OverMemoryBudget { needed, budget } => {
                FieldMeshError::OverMemoryBudget { needed, budget }
            }
        }
    }
}

pub(crate) fn guarded<T>(
    body: impl FnOnce() -> Result<T, FieldMeshError>,
) -> Result<T, FieldMeshError> {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|payload| {
        let reason = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown".to_owned());
        Err(FieldMeshError::Panicked { reason })
    })
}

/// A GPU to decode on: its own (opened on first use) or one the host shares, such as the
/// renderer's, so the decode counts against its memory budget.
#[derive(Clone, Copy)]
pub(crate) enum Gpu<'a> {
    /// The field's own device.
    Own,
    /// The host's device, queue and name.
    Shared(&'a wgpu::Device, &'a wgpu::Queue, &'a str),
}

/// The GPU decoders opened so far, one per device and precision, kept for the next call
/// (opening one, and compiling its shaders, takes tens of milliseconds). A failure isn't kept:
/// the next call tries again, since a GPU can be unavailable for a while (an iOS app in the
/// background has no Metal). A shared device's decoder holds a reference to it: a host shares
/// one device for the life of the app (the renderer's).
fn gpu(on: Gpu<'_>, precision: Precision) -> Result<&'static GpuDecoder, FieldError> {
    type Opened = Mutex<Vec<(Option<wgpu::Device>, Precision, &'static GpuDecoder)>>;
    static OPENED: OnceLock<Opened> = OnceLock::new();
    let mut opened = OPENED
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let key = match on {
        Gpu::Own => None,
        Gpu::Shared(device, ..) => Some(device.clone()),
    };
    if let Some((.., gpu)) = opened.iter().find(|(d, p, _)| *d == key && *p == precision) {
        return Ok(gpu);
    }
    let decoder = match on {
        Gpu::Own => GpuDecoder::new(precision)?,
        Gpu::Shared(device, queue, name) => {
            GpuDecoder::with_device(device.clone(), queue.clone(), precision, name.into())?
        }
    };
    // Leaked on purpose: one per device and precision for the life of the app.
    let gpu: &'static GpuDecoder = Box::leak(Box::new(decoder));
    opened.push((key, precision, gpu));
    Ok(gpu)
}

fn triplane_in(triplane: FieldTriplane) -> Result<Triplane, FieldError> {
    match triplane {
        FieldTriplane::Manifest { json, sidecar } => Triplane::from_manifest(&json, &sidecar),
        FieldTriplane::Values {
            channels,
            rows,
            columns,
            values,
            radius,
        } => Triplane::new(
            channels as usize,
            rows as usize,
            columns as usize,
            values,
            PlaneAxes::TRIPOSR,
            radius,
        ),
    }
}

fn milliseconds(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

/// Decodes `triplane` with `decoder` on the GPU or CPU `options` choose, then meshes and makes
/// it printable: what both the UniFFI and the C entry points run.
pub(crate) fn mesh_triplane(
    triplane: TriplaneView<'_>,
    decoder: &Decoder,
    options: &FieldMeshOptions,
    on: Gpu<'_>,
) -> Result<FieldMeshResult, FieldMeshError> {
    let resolution = match options.resolution {
        Some(r) => r as usize,
        None => decoder
            .meshing
            .resolution
            .ok_or_else(|| FieldMeshError::BadOption {
                reason: "no resolution: the decoder's manifest has none, so pass one".into(),
            })?,
    };
    let decode_options = DecodeOptions {
        resolution,
        iso_level: options.iso_level,
        memory_budget: options.memory_budget,
    };
    let start = Instant::now();
    let on_gpu = |precision| -> Result<(FieldGrid, String), FieldError> {
        let gpu = gpu(on, precision)?;
        let half = gpu.uses_half(triplane, decoder)?;
        let grid = gpu.decode(triplane, decoder, &decode_options)?;
        let bits = match (half, gpu.supports_half()) {
            (true, _) => "16-bit",
            (false, true) => "32-bit (values too large for 16-bit)",
            (false, false) => "32-bit",
        };
        Ok((grid, format!("{} {bits}", gpu.adapter())))
    };
    let on_cpu = || -> Result<(FieldGrid, String), FieldError> {
        Ok((decode(triplane, decoder, &decode_options)?, "CPU".into()))
    };
    let (grid, used) = match options.decoder {
        FieldDecoderChoice::Gpu => on_gpu(Precision::F32)?,
        FieldDecoderChoice::GpuHalf => on_gpu(Precision::F16)?,
        FieldDecoderChoice::Cpu => on_cpu()?,
        FieldDecoderChoice::Automatic => match gpu(on, Precision::Automatic) {
            Ok(_) => on_gpu(Precision::Automatic)?,
            // No usable GPU: the CPU, and the report's `decoder` says so.
            Err(FieldError::Gpu(_)) => on_cpu()?,
            Err(other) => return Err(other.into()),
        },
    };
    let decode_ms = milliseconds(start);
    finish(grid.view(), options, used, decode_ms)
}

/// Meshes `grid` at `options`' iso level, if it names one, and makes it printable.
pub(crate) fn mesh_grid(
    grid: FieldGridView<'_>,
    options: &FieldMeshOptions,
) -> Result<FieldMeshResult, FieldMeshError> {
    let grid = match options.iso_level {
        Some(level) => grid.with_iso_level(level)?,
        None => grid,
    };
    finish(grid, options, "grid".into(), 0.0)
}

/// Meshes `grid` and makes it printable, filling in the result.
fn finish(
    grid: FieldGridView<'_>,
    options: &FieldMeshOptions,
    decoder: String,
    decode_ms: f64,
) -> Result<FieldMeshResult, FieldMeshError> {
    let start = Instant::now();
    let mesh = grid.mesh()?;
    let extract_ms = milliseconds(start);
    let start = Instant::now();
    let print = PrintOptions {
        base: if options.flat_base {
            PrintOptions::height(options.height_mm).base
        } else {
            BaseCut::None
        },
        ..PrintOptions::height(options.height_mm)
    };
    let (printed, report) = printable(&mesh, &print)?;
    let printable_ms = milliseconds(start);
    Ok(FieldMeshResult {
        positions: printed.positions.iter().flatten().copied().collect(),
        indices: printed.flat_indices(),
        closed: report.closed,
        triangle_count: report.triangle_count as u64,
        bounds: report
            .bounds
            .min
            .into_iter()
            .chain(report.bounds.max)
            .collect(),
        extracted_triangles: mesh.triangle_count() as u64,
        filled_holes: report.repair.filled_holes as u64,
        decoder,
        resolution: grid.shape()[0] as u32,
        decode_ms,
        extract_ms,
        printable_ms,
    })
}

/// A manifest file and the sidecar its `data.file` names.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct FieldFile {
    /// The manifest's JSON.
    pub json: String,
    /// The sidecar's bytes.
    pub sidecar: Vec<u8>,
}

/// Reads the manifest at `path` and its sidecar, which must be a relative path inside the
/// manifest's folder: the one place a platform resolves a manifest's file name.
#[uniffi::export]
pub fn field_read_manifest(path: String) -> Result<FieldFile, FieldMeshError> {
    guarded(|| {
        let (json, sidecar) = sampo3d_field::read_manifest(std::path::Path::new(&path))?;
        Ok(FieldFile { json, sidecar })
    })
}

/// A triplane decoded by `decoder` (a `sampo3d-triplane-decoder` manifest's JSON and its
/// sidecar's bytes), meshed closed and made printable.
#[uniffi::export]
pub fn field_mesh_from_triplane(
    triplane: FieldTriplane,
    decoder_json: String,
    decoder_sidecar: Vec<u8>,
    options: FieldMeshOptions,
) -> Result<FieldMeshResult, FieldMeshError> {
    guarded(|| {
        let triplane = triplane_in(triplane)?;
        let decoder = Decoder::from_manifest(&decoder_json, &decoder_sidecar)?;
        mesh_triplane(triplane.view(), &decoder, &options, Gpu::Own)
    })
}

/// A ready grid (a `sampo3d-field-grid` manifest's JSON and its sidecar's bytes), meshed
/// closed and made printable. `options.resolution` and `options.decoder` don't apply.
#[uniffi::export]
pub fn field_mesh_from_grid(
    grid_json: String,
    grid_sidecar: Vec<u8>,
    options: FieldMeshOptions,
) -> Result<FieldMeshResult, FieldMeshError> {
    guarded(|| {
        let grid = FieldGrid::from_manifest(&grid_json, &grid_sidecar)?;
        mesh_grid(grid.view(), &options)
    })
}
