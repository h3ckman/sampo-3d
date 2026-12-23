// SPDX-License-Identifier: MPL-2.0
//! Photo to 3D on the host's own memory, through C (h3ckman/sampo-3d#94): a triplane or grid the
//! host holds (its numbers, or its Metal buffer) is meshed without a copy, the triplane decoded
//! on the renderer's GPU context. UniFFI copies what crosses it, so these few calls are C, in
//! the renderer's style; they run the same meshing as the UniFFI calls.
//!
//! **Lifetimes.** Every pointer passed in is borrowed for the call only: Sampo3D reads it
//! during the call and keeps nothing after it returns. The memory it points at must stay alive,
//! and unwritten, until the call returns. A `VKFMeshResult` is the caller's, freed with
//! `vkf_mesh_result_destroy`; the arrays its accessors return live as long as it does.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::{CString, c_char, c_void};

use sampo3d_field::{Decoder, FieldGridView, Inside, PlaneAxes, SampleType, Samples, TriplaneView};
use sampo3d_render::Context;

use crate::{FieldDecoderChoice, FieldMeshError, FieldMeshOptions, FieldMeshResult, Gpu};

pub const VKF_OK: i32 = 0;
/// An input isn't readable or doesn't fit the others; a null pointer where one is needed.
pub const VKF_ERR_BAD_INPUT: i32 = 1;
/// An option isn't usable.
pub const VKF_ERR_BAD_OPTION: i32 = 2;
/// The field never crosses its iso level, so there's no surface.
pub const VKF_ERR_NO_SURFACE: i32 = 3;
/// The GPU couldn't be used, or failed (out of GPU memory included).
pub const VKF_ERR_GPU: i32 = 4;
/// The decode would take more memory than `memory_budget` allows; nothing was allocated.
/// `vkf_last_error_memory` gives the numbers.
pub const VKF_ERR_OVER_MEMORY_BUDGET: i32 = 5;
/// The core panicked: a bug in the core, never in the input.
pub const VKF_ERR_INTERNAL: i32 = 6;

/// 32-bit floats.
pub const VKF_SAMPLES_F32: u32 = 0;
/// 16-bit floats (IEEE half).
pub const VKF_SAMPLES_F16: u32 = 1;

/// Values above the level are inside: a density.
pub const VKF_INSIDE_GREATER: u32 = 0;
/// Values below the level are inside: a signed distance.
pub const VKF_INSIDE_LESS: u32 = 1;

/// The GPU (16-bit where it can), or the CPU where there's no usable GPU.
pub const VKF_DECODER_AUTOMATIC: u32 = 0;
/// The GPU at 32 bits.
pub const VKF_DECODER_GPU: u32 = 1;
/// The GPU at 16 bits.
pub const VKF_DECODER_GPU_HALF: u32 = 2;
/// The CPU reference.
pub const VKF_DECODER_CPU: u32 = 3;

/// The host's numbers: `count` of `sample_type`, either at `values` (any memory, aligned for
/// the type) or in `metal_buffer` (an `id<MTLBuffer>` in shared storage) from `metal_offset`
/// bytes. Exactly one of `values` and `metal_buffer` is set. `metal_offset` is a multiple of
/// the type's size; for a triplane, which the GPU binds in place, a multiple of 32 bytes (Apple
/// GPUs' storage-binding alignment).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkfSamples {
    pub values: *const c_void,
    pub metal_buffer: *const c_void,
    pub metal_offset: u64,
    pub count: usize,
    /// A `VKF_SAMPLES_*` value.
    pub sample_type: u32,
}

/// A triplane, `[3, channels, rows, columns]`, with TripoSR's planes over −radius..radius.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkfTriplane {
    pub samples: VkfSamples,
    pub channels: u32,
    pub rows: u32,
    pub columns: u32,
    pub radius: f32,
}

/// A grid of samples, z fastest, from `min` to `max` (millimeters, Z up).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkfGrid {
    pub samples: VkfSamples,
    pub shape: [u32; 3],
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub iso_level: f32,
    /// A `VKF_INSIDE_*` value.
    pub inside: u32,
}

/// How to mesh and make printable, as `FieldMeshOptions` in the UniFFI bindings.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkfMeshOptions {
    /// Grid points per side, when `has_resolution`; else the decoder's own. Not for a grid.
    pub has_resolution: bool,
    pub resolution: u32,
    /// The density at the surface, when `has_iso_level`; else the decoder's or the grid's.
    pub has_iso_level: bool,
    pub iso_level: f32,
    /// The printed height, in millimeters.
    pub height_mm: f64,
    /// Cut a flat base where the mesh's lowest flat region is.
    pub flat_base: bool,
    /// A `VKF_DECODER_*` value. Not for a grid.
    pub decoder: u32,
    /// The most memory the decode may take, in bytes, when `has_memory_budget`.
    pub has_memory_budget: bool,
    pub memory_budget: u64,
}

/// What made the mesh, as `FieldMeshResult` in the UniFFI bindings, less the arrays.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkfMeshReport {
    pub closed: bool,
    pub triangle_count: u64,
    /// min x, y, z then max x, y, z, in millimeters.
    pub bounds: [f32; 6],
    pub extracted_triangles: u64,
    pub filled_holes: u64,
    pub resolution: u32,
    pub decode_ms: f64,
    pub extract_ms: f64,
    pub printable_ms: f64,
    /// What decoded the grid, NUL-terminated, cut at a character boundary to fit.
    pub decoder: [c_char; 128],
}

/// A printable mesh and its report.
pub struct MeshResult(FieldMeshResult);

thread_local! {
    static LAST_ERROR: RefCell<(CString, u64, u64)> = RefCell::new((CString::default(), 0, 0));
}

fn code(error: &FieldMeshError) -> i32 {
    match error {
        FieldMeshError::BadInput { .. } => VKF_ERR_BAD_INPUT,
        FieldMeshError::BadOption { .. } => VKF_ERR_BAD_OPTION,
        FieldMeshError::NoSurface => VKF_ERR_NO_SURFACE,
        FieldMeshError::Gpu { .. } => VKF_ERR_GPU,
        FieldMeshError::OverMemoryBudget { .. } => VKF_ERR_OVER_MEMORY_BUDGET,
        FieldMeshError::Panicked { .. } => VKF_ERR_INTERNAL,
    }
}

/// Runs `body` (panics caught), storing its result in `out` or its error for
/// `vkf_last_error`.
fn run(
    out: *mut *mut MeshResult,
    body: impl FnOnce() -> Result<FieldMeshResult, FieldMeshError>,
) -> i32 {
    // SAFETY: the caller gives a valid pointer or null, which is refused.
    let Some(out) = (unsafe { out.as_mut() }) else {
        return fail(&bad("no out pointer"));
    };
    match crate::guarded(body) {
        Ok(result) => {
            *out = Box::into_raw(Box::new(MeshResult(result)));
            VKF_OK
        }
        Err(error) => fail(&error),
    }
}

fn fail(error: &FieldMeshError) -> i32 {
    let (needed, budget) = match error {
        FieldMeshError::OverMemoryBudget { needed, budget } => (*needed, *budget),
        _ => (0, 0),
    };
    let message = CString::new(error.to_string().replace('\0', " ")).unwrap_or_default();
    LAST_ERROR.with(|e| *e.borrow_mut() = (message, needed, budget));
    code(error)
}

fn bad(reason: &str) -> FieldMeshError {
    FieldMeshError::BadInput {
        reason: reason.into(),
    }
}

fn sample_type(code: u32) -> Result<SampleType, FieldMeshError> {
    match code {
        VKF_SAMPLES_F32 => Ok(SampleType::F32),
        VKF_SAMPLES_F16 => Ok(SampleType::F16),
        other => Err(bad(&format!(
            "sample type {other}; VKF_SAMPLES_F32 or _F16"
        ))),
    }
}

/// The host's numbers, read in place.
///
/// # Safety
/// As the module says: `samples` describes memory that lives, unwritten, for `'a`.
unsafe fn samples<'a>(samples: &VkfSamples) -> Result<Samples<'a>, FieldMeshError> {
    let kind = sample_type(samples.sample_type)?;
    match (samples.values.is_null(), samples.metal_buffer.is_null()) {
        (false, true) => {
            let size = kind.size() as usize;
            if !(samples.values as usize).is_multiple_of(size) {
                return Err(bad(&format!(
                    "{kind:?} numbers at {:p}, not aligned to {size} bytes",
                    samples.values
                )));
            }
            // SAFETY: the caller's pointer to `count` numbers of this type, alignment checked,
            // alive and unwritten for 'a.
            Ok(unsafe {
                match kind {
                    SampleType::F32 => Samples::F32(std::slice::from_raw_parts(
                        samples.values.cast(),
                        samples.count,
                    )),
                    SampleType::F16 => Samples::F16(std::slice::from_raw_parts(
                        samples.values.cast(),
                        samples.count,
                    )),
                }
            })
        }
        // SAFETY: as this function's.
        #[cfg(target_vendor = "apple")]
        (true, false) => Ok(unsafe { metal(samples, kind) }?.samples()),
        #[cfg(not(target_vendor = "apple"))]
        (true, false) => Err(bad("a Metal buffer, where there's no Metal")),
        _ => Err(bad("set exactly one of values and metal_buffer")),
    }
}

/// The host's Metal buffer, borrowed.
///
/// # Safety
/// `samples.metal_buffer` is an `id<MTLBuffer>`, alive and its bytes unwritten for `'a`.
#[cfg(target_vendor = "apple")]
unsafe fn metal<'a>(
    samples: &VkfSamples,
    kind: SampleType,
) -> Result<sampo3d_field::MetalSamples<'a>, FieldMeshError> {
    use objc2::runtime::ProtocolObject;
    use objc2_metal::MTLBuffer;
    // SAFETY: the caller's `id<MTLBuffer>`, alive for 'a; Swift passes it unretained, and the
    // reference holds no retain of its own.
    let buffer: &'a ProtocolObject<dyn MTLBuffer> =
        unsafe { &*samples.metal_buffer.cast::<ProtocolObject<dyn MTLBuffer>>() };
    // SAFETY: the caller promises the bytes are unwritten for 'a.
    Ok(unsafe {
        sampo3d_field::MetalSamples::new(
            buffer,
            sampo3d_field::ByteOffset(samples.metal_offset),
            kind,
            sampo3d_field::ElementCount(samples.count),
        )
    }?)
}

fn mesh_options(options: &VkfMeshOptions) -> Result<FieldMeshOptions, FieldMeshError> {
    let decoder = match options.decoder {
        VKF_DECODER_AUTOMATIC => FieldDecoderChoice::Automatic,
        VKF_DECODER_GPU => FieldDecoderChoice::Gpu,
        VKF_DECODER_GPU_HALF => FieldDecoderChoice::GpuHalf,
        VKF_DECODER_CPU => FieldDecoderChoice::Cpu,
        other => {
            return Err(FieldMeshError::BadOption {
                reason: format!("decoder {other}; a VKF_DECODER_* value"),
            });
        }
    };
    Ok(FieldMeshOptions {
        resolution: options.has_resolution.then_some(options.resolution),
        iso_level: options.has_iso_level.then_some(options.iso_level),
        height_mm: options.height_mm,
        flat_base: options.flat_base,
        decoder,
        memory_budget: options.has_memory_budget.then_some(options.memory_budget),
    })
}

/// `length` bytes at `pointer`, or an empty slice for none.
///
/// # Safety
/// As the module says.
unsafe fn bytes<'a>(pointer: *const u8, length: usize) -> Result<&'a [u8], FieldMeshError> {
    if pointer.is_null() {
        return if length == 0 {
            Ok(&[])
        } else {
            Err(bad("a null pointer for bytes"))
        };
    }
    // SAFETY: the caller's `length` bytes, alive for the call.
    Ok(unsafe { std::slice::from_raw_parts(pointer, length) })
}

/// The host's triplane, read in place: from its Metal buffer, bound on the GPU without a copy,
/// or from its numbers.
///
/// # Safety
/// As the module says: what `triplane.samples` points at lives, unwritten, for `'a`.
unsafe fn triplane_view<'a>(triplane: &VkfTriplane) -> Result<TriplaneView<'a>, FieldMeshError> {
    let (channels, rows, columns) = (
        triplane.channels as usize,
        triplane.rows as usize,
        triplane.columns as usize,
    );
    #[cfg(target_vendor = "apple")]
    if triplane.samples.values.is_null() && !triplane.samples.metal_buffer.is_null() {
        let kind = sample_type(triplane.samples.sample_type)?;
        // SAFETY: as this function's.
        let metal = unsafe { metal(&triplane.samples, kind) }?;
        return Ok(TriplaneView::with_metal_buffer(
            channels,
            rows,
            columns,
            metal,
            PlaneAxes::TRIPOSR,
            triplane.radius,
        )?);
    }
    Ok(TriplaneView::new(
        channels,
        rows,
        columns,
        // SAFETY: as this function's.
        unsafe { samples(&triplane.samples) }?,
        PlaneAxes::TRIPOSR,
        triplane.radius,
    )?)
}

/// Decodes the host's triplane with `decoder` (a `sampo3d-triplane-decoder` manifest's JSON and
/// its sidecar's bytes) on `context`'s GPU, then meshes it closed and makes it printable. A
/// triplane in a Metal buffer must be on `context`'s Metal device: set the model's
/// `MLModelConfiguration.preferredMetalDevice` to it.
///
/// # Safety
/// Every pointer is valid, or null where the module says it may be, and lives as it says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkf_mesh_triplane(
    context: *const Context,
    triplane: *const VkfTriplane,
    decoder_json: *const u8,
    decoder_json_length: usize,
    decoder_sidecar: *const u8,
    decoder_sidecar_length: usize,
    options: *const VkfMeshOptions,
    out: *mut *mut MeshResult,
) -> i32 {
    run(out, || {
        // SAFETY: the caller's pointers, valid or null for the call.
        let (context, triplane, options_in) = unsafe {
            (
                context.as_ref().ok_or_else(|| bad("no context"))?,
                triplane.as_ref().ok_or_else(|| bad("no triplane"))?,
                options.as_ref().ok_or_else(|| bad("no options"))?,
            )
        };
        // SAFETY: as above.
        let (json, sidecar) = unsafe {
            (
                bytes(decoder_json, decoder_json_length)?,
                bytes(decoder_sidecar, decoder_sidecar_length)?,
            )
        };
        let json = std::str::from_utf8(json).map_err(|e| bad(&format!("decoder JSON: {e}")))?;
        let decoder = Decoder::from_manifest(json, sidecar)?;
        // SAFETY: the caller's numbers or buffer, alive and unwritten for the call.
        let view = unsafe { triplane_view(triplane) }?;
        let name = context.adapter_description();
        crate::mesh_triplane(
            view,
            &decoder,
            &mesh_options(options_in)?,
            Gpu::Shared(context.device(), context.queue(), &name),
        )
    })
}

/// Meshes the host's grid closed and makes it printable, reading it in place.
///
/// # Safety
/// Every pointer is valid and lives as the module says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkf_mesh_grid(
    grid: *const VkfGrid,
    options: *const VkfMeshOptions,
    out: *mut *mut MeshResult,
) -> i32 {
    run(out, || {
        // SAFETY: the caller's pointers, valid or null for the call.
        let (grid, options_in) = unsafe {
            (
                grid.as_ref().ok_or_else(|| bad("no grid"))?,
                options.as_ref().ok_or_else(|| bad("no options"))?,
            )
        };
        let inside = match grid.inside {
            VKF_INSIDE_GREATER => Inside::Greater,
            VKF_INSIDE_LESS => Inside::Less,
            other => return Err(bad(&format!("inside {other}; a VKF_INSIDE_* value"))),
        };
        let view = FieldGridView::new(
            grid.shape.map(|n| n as usize),
            grid.min,
            grid.max,
            // SAFETY: the caller's numbers, alive and unwritten for the call.
            unsafe { samples(&grid.samples) }?,
            grid.iso_level,
            inside,
        )?;
        crate::mesh_grid(view, &mesh_options(options_in)?)
    })
}

/// The mesh's positions: x, y, z per position, `*count` floats.
///
/// # Safety
/// `result` came from a `vkf_mesh_*` call; `count` is a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkf_mesh_result_positions(
    result: *const MeshResult,
    count: *mut usize,
) -> *const f32 {
    // SAFETY: the caller's result and count pointer.
    let (Some(result), Some(count)) = (unsafe { result.as_ref() }, unsafe { count.as_mut() })
    else {
        return std::ptr::null();
    };
    *count = result.0.positions.len();
    result.0.positions.as_ptr()
}

/// The mesh's triangles: three indices each, counter-clockwise from outside, `*count` in all.
///
/// # Safety
/// As `vkf_mesh_result_positions`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkf_mesh_result_indices(
    result: *const MeshResult,
    count: *mut usize,
) -> *const u32 {
    // SAFETY: the caller's result and count pointer.
    let (Some(result), Some(count)) = (unsafe { result.as_ref() }, unsafe { count.as_mut() })
    else {
        return std::ptr::null();
    };
    *count = result.0.indices.len();
    result.0.indices.as_ptr()
}

/// Fills `out` with what made the mesh.
///
/// # Safety
/// `result` came from a `vkf_mesh_*` call; `out` is a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkf_mesh_result_report(
    result: *const MeshResult,
    out: *mut VkfMeshReport,
) -> i32 {
    // SAFETY: the caller's result and out pointer.
    let (Some(result), Some(out)) = (unsafe { result.as_ref() }, unsafe { out.as_mut() }) else {
        return fail(&bad("no result or no out pointer"));
    };
    let r = &result.0;
    let mut decoder = [0 as c_char; 128];
    let mut end = r.decoder.len().min(decoder.len() - 1);
    while !r.decoder.is_char_boundary(end) {
        end -= 1;
    }
    for (slot, byte) in decoder.iter_mut().zip(&r.decoder.as_bytes()[..end]) {
        *slot = *byte as c_char;
    }
    let mut bounds = [0.0f32; 6];
    for (slot, value) in bounds.iter_mut().zip(&r.bounds) {
        *slot = *value;
    }
    *out = VkfMeshReport {
        closed: r.closed,
        triangle_count: r.triangle_count,
        bounds,
        extracted_triangles: r.extracted_triangles,
        filled_holes: r.filled_holes,
        resolution: r.resolution,
        decode_ms: r.decode_ms,
        extract_ms: r.extract_ms,
        printable_ms: r.printable_ms,
        decoder,
    };
    VKF_OK
}

/// Frees a result.
///
/// # Safety
/// `result` came from a `vkf_mesh_*` call and isn't used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkf_mesh_result_destroy(result: *mut MeshResult) {
    if !result.is_null() {
        // SAFETY: made by Box::into_raw in `run`, freed once.
        drop(unsafe { Box::from_raw(result) });
    }
}

/// The message for the last error on this thread.
#[unsafe(no_mangle)]
pub extern "C" fn vkf_last_error() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().0.as_ptr())
}

/// For `VKF_ERR_OVER_MEMORY_BUDGET`, the bytes the decode needed and the budget it had.
///
/// # Safety
/// `needed` and `budget` are valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkf_last_error_memory(needed: *mut u64, budget: *mut u64) {
    LAST_ERROR.with(|e| {
        let e = e.borrow();
        // SAFETY: the caller's pointers, valid or null (skipped).
        unsafe {
            if let Some(needed) = needed.as_mut() {
                *needed = e.1;
            }
            if let Some(budget) = budget.as_mut() {
                *budget = e.2;
            }
        }
    });
}
