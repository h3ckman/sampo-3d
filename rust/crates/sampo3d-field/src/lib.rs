// SPDX-License-Identifier: MPL-2.0
//! Photo to 3D's shared half (h3ckman/sampo-3d#72): a model's output made into a closed,
//! printable mesh, the same on every platform.
//!
//! The app's platform layer runs the model's big stages (TripoSR's image reader and
//! transformer) and hands over a [`Triplane`]. Sampo3D decodes it, point by point, with the
//! model's small [`Decoder`] into a density grid, a [`FieldGrid`]: on the GPU
//! (`GpuDecoder`, a wgpu compute shader, with the `gpu` feature) or on the CPU ([`decode`], the reference the GPU is
//! tested against). A backend whose decoder is too big for that hands over a [`FieldGrid`]
//! instead. Either way the grid is meshed ([`FieldGrid::mesh`], marching cubes over the grid
//! padded with empty space, so the surface closes) and made printable ([`printable`]: repair,
//! the height asked for, a flat base).
//!
//! The inputs are files in Sampo3D's formats (`spec/formats/`, each a JSON manifest with a
//! safetensors sidecar): [`Triplane::load`], [`Decoder::load`] and [`FieldGrid::load`].
//!
//! Or the host's own memory, borrowed for one call and read in place (h3ckman/sampo-3d#94):
//! [`TriplaneView`] and [`FieldGridView`] over [`Samples`], 32-bit or 16-bit (widened exactly as
//! they're read). On Apple platforms a triplane in the host's Metal buffer
//! (`TriplaneView::with_metal_buffer`, with the `gpu` feature) is bound by the GPU decoder
//! without a copy; it must be on the decoder's device, and a buffer the CPU can't read, too short
//! or misaligned is refused ([`FieldError::HostBuffer`]), never copied instead.
//!
//! ```
//! use sampo3d_field::{FieldGrid, Inside, PrintOptions, printable};
//!
//! // A sphere as a signed distance, 24 samples a side over −1..1.
//! let n = 24;
//! let at = |i: usize| -1.0 + 2.0 * i as f32 / (n - 1) as f32;
//! let mut values = Vec::new();
//! for i in 0..n {
//!     for j in 0..n {
//!         for k in 0..n {
//!             values.push((at(i).powi(2) + at(j).powi(2) + at(k).powi(2)).sqrt() - 0.8);
//!         }
//!     }
//! }
//! let grid = FieldGrid::new([n; 3], [-1.0; 3], [1.0; 3], values, 0.0, Inside::Less).unwrap();
//! let (mesh, report) = printable(&grid.mesh().unwrap(), &PrintOptions::height(40.0)).unwrap();
//! assert!(report.closed);
//! assert!((report.bounds.size()[2] - 40.0).abs() < 1e-3);
//! # let _ = mesh;
//! ```
#![deny(missing_docs)]

mod decoder;
mod format;
#[cfg(feature = "gpu")]
mod gpu;
mod grid;
#[cfg(all(target_vendor = "apple", feature = "gpu"))]
mod metal;
mod printable;
mod safetensors;
mod triplane;

pub use decoder::{
    Activation, DecodeOptions, Decoder, DensityActivation, FeatureReduction, Layer, MAX_RESOLUTION,
    Meshing, Sample, cpu_decode_peak_bytes, decode,
};
pub use format::{
    FIELD_GRID_FORMAT, FORMAT_VERSION, TRIPLANE_DECODER_FORMAT, TRIPLANE_FORMAT, read_manifest,
};
#[cfg(feature = "gpu")]
pub use gpu::{GpuDecoder, Precision};
pub use grid::{FieldGrid, FieldGridView, Quantity};
#[cfg(all(target_vendor = "apple", feature = "gpu"))]
pub use metal::{ByteOffset, MetalSamples};
pub use printable::{BaseCut, PrintOptions, PrintableReport, printable};
pub use safetensors::Dtype;
pub use sampo3d_mesh::{ByteLength, ElementCount, F16Bits, Inside, SampleType, Samples};
pub use triplane::{ModelAxis, PlaneAxes, Triplane, TriplaneView};

/// Why a field couldn't be read, decoded or meshed.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldError {
    /// A manifest isn't one this reader knows: its format, version or a field.
    Manifest(String),
    /// A sidecar file isn't readable safetensors, or lacks a tensor the manifest names.
    Sidecar(String),
    /// The parts don't fit together: a shape, a dtype or a radius disagrees.
    Mismatch(String),
    /// A file couldn't be read.
    Io(String),
    /// An option isn't usable (a resolution under 2, a height that isn't a positive number).
    BadOption(String),
    /// The grid never crosses its iso level, so there's no surface.
    NoSurface,
    /// The GPU couldn't be used, or failed.
    Gpu(String),
    /// The host's buffer can't be read as given: not CPU-readable, too short, misaligned, or
    /// made by another GPU than the decoder's. Nothing is copied to work around it.
    HostBuffer(String),
    /// The work would take more memory than the caller's budget allows; nothing was allocated.
    OverMemoryBudget {
        /// Bytes the work would take at its peak.
        needed: u64,
        /// Bytes the caller allowed.
        budget: u64,
    },
}

impl std::fmt::Display for FieldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FieldError::Manifest(r) => write!(f, "bad manifest: {r}"),
            FieldError::Sidecar(r) => write!(f, "bad sidecar: {r}"),
            FieldError::Mismatch(r) => write!(f, "the inputs don't fit together: {r}"),
            FieldError::Io(r) => write!(f, "couldn't read a file: {r}"),
            FieldError::BadOption(r) => write!(f, "bad option: {r}"),
            FieldError::NoSurface => write!(f, "the grid never crosses its iso level"),
            FieldError::Gpu(r) => write!(f, "GPU: {r}"),
            FieldError::HostBuffer(r) => write!(f, "the host's buffer: {r}"),
            FieldError::OverMemoryBudget { needed, budget } => write!(
                f,
                "needs {needed} bytes of memory at its peak, over the budget of {budget}"
            ),
        }
    }
}

impl std::error::Error for FieldError {}

impl From<sampo3d_mesh::IsoGridError> for FieldError {
    fn from(e: sampo3d_mesh::IsoGridError) -> FieldError {
        FieldError::Mismatch(e.to_string())
    }
}
