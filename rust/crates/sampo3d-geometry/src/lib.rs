// SPDX-License-Identifier: MPL-2.0
//! The geometry every generator builds with: [`Solid`]s in 3D, [`Shape`]s in 2D.
//!
//! Millimeters, Z up, `f64` throughout; out comes a [`sampo3d_mesh::Mesh`]. Underneath is
//! Manifold in pure Rust (our fork of `manifold-rust`, Apache-2.0), so every solid is closed and
//! manifold. Nothing here names a kernel type: a move to another kernel touches this crate only.
//!
//! - **Round things** are regular polygons of [`DEFAULT_SEGMENTS`] sides unless a call takes a
//!   count: circles, cylinders, cones, spheres, revolves and round offsets.
//! - **Bad inputs never panic.** A non-finite number, a negative size or a zero normal makes a
//!   *failed* solid or shape, which is empty and carries a [`GeometryError`] through every later
//!   operation; [`Solid::check`] turns it into a `Result`, and `?` turns that into a
//!   [`BuildError`](sampo3d_generators::BuildError). A zero size makes an empty solid or
//!   shape, which is not a failure.
//! - **Cancellation:** a build calls `cx.checkpoint()?` between steps. [`Solid::union_all_checked`]
//!   and [`Solid::difference_all_checked`] also stop inside a long batch, between its booleans.
//!   One boolean, once started, runs to the end.
//! - **Every core on native targets:** the kernel's `parallel` feature (rayon) is on, so a big
//!   boolean takes about half the time, with output bit-identical to one core; WebAssembly
//!   builds run on one thread. A cancel still waits out the boolean in progress: one boolean
//!   takes no token here, and a batch checks between its booleans (h3ckman/sampo-3d#91).
//!
//! ```
//! use sampo3d_geometry::{DEFAULT_SEGMENTS, Solid};
//!
//! let cube = Solid::cube([20.0, 20.0, 20.0]);
//! let hole = Solid::cylinder(30.0, 5.0).translate([10.0, 10.0, -5.0]);
//! let part = cube.difference(&hole).check().unwrap();
//! let mesh = part.to_mesh();
//! assert!(mesh.is_watertight());
//! assert_eq!(mesh.piece_count(), 1);
//! let n = DEFAULT_SEGMENTS as f64;
//! let hole_area = n / 2.0 * 25.0 * (2.0 * std::f64::consts::PI / n).sin();
//! assert!((part.volume() - (8000.0 - hole_area * 20.0)).abs() < 1e-6);
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod error;
mod shape;
mod solid;

pub use error::GeometryError;
pub use sampo3d_mesh::{Bounds, Mesh};
pub use shape::{Extrude, Join, MAX_TWIST_DEGREES, MITER_LIMIT, Rect, Shape};
pub use solid::Solid;

/// The sides of every round thing made without a count: a circle is a regular 96-gon with a
/// vertex on +X. The conformance vectors are computed against it.
pub const DEFAULT_SEGMENTS: u32 = 96;

/// The most sides a round thing may have; more is an invalid input. A sphere of this many has
/// about half a million triangles.
pub const MAX_SEGMENTS: u32 = 1024;

/// The most extra slices an extrusion may have ([`Extrude::divisions`]); more is an invalid input.
pub const MAX_DIVISIONS: u32 = 1024;

/// The most vertices an extrusion or revolve may make: the shape's vertices times its slices or
/// steps. More is an invalid input, so a build can't run out of memory in the kernel.
pub const MAX_SWEPT_VERTICES: usize = 4_000_000;

/// Whether a plane or mirror normal is finite and long enough to make unit length.
fn usable_normal(normal: &[f64]) -> bool {
    let length = normal.iter().map(|c| c * c).sum::<f64>().sqrt();
    length.is_normal() && normal.iter().all(|c| (c / length).is_finite())
}

fn segments_or_error(segments: u32, what: &'static str) -> Result<i32, GeometryError> {
    if (3..=MAX_SEGMENTS).contains(&segments) {
        Ok(segments as i32)
    } else {
        Err(GeometryError::InvalidInput { what })
    }
}
