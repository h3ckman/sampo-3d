// SPDX-License-Identifier: MPL-2.0
//! A triplane and how a point reads it: PyTorch's `grid_sample`, bilinear, `align_corners`
//! false, zero padding, as TripoSR's `query_triplane` calls it (tsr/models/nerf_renderer.py).

use std::path::Path;

use crate::FieldError;
use crate::format::{self, TRIPLANE_FORMAT, TriplaneManifest, check_up_axis};
use crate::safetensors::SafeTensors;

/// A model axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelAxis {
    /// x.
    X,
    /// y.
    Y,
    /// z, up.
    Z,
}

impl ModelAxis {
    /// The axis's index in a point: 0, 1 or 2.
    pub fn index(self) -> usize {
        match self {
            ModelAxis::X => 0,
            ModelAxis::Y => 1,
            ModelAxis::Z => 2,
        }
    }

    fn parse(name: &str) -> Result<ModelAxis, FieldError> {
        match name {
            "x" => Ok(ModelAxis::X),
            "y" => Ok(ModelAxis::Y),
            "z" => Ok(ModelAxis::Z),
            other => Err(FieldError::Manifest(format!("axis {other}; x, y or z"))),
        }
    }
}

/// Which model axis runs along a plane's columns (`grid_sample`'s first coordinate) and which
/// along its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlaneAxes {
    /// Along the columns.
    pub columns: ModelAxis,
    /// Along the rows.
    pub rows: ModelAxis,
}

impl PlaneAxes {
    /// TripoSR's planes: (x, y), (x, z), (y, z).
    pub const TRIPOSR: [PlaneAxes; 3] = [
        PlaneAxes {
            columns: ModelAxis::X,
            rows: ModelAxis::Y,
        },
        PlaneAxes {
            columns: ModelAxis::X,
            rows: ModelAxis::Z,
        },
        PlaneAxes {
            columns: ModelAxis::Y,
            rows: ModelAxis::Z,
        },
    ];
}

/// Three feature planes over −radius..radius on each axis: `values[((p · C + c) · H + h) · W
/// + w]` is plane p's channel c at row h, column w.
#[derive(Clone, Debug, PartialEq)]
pub struct Triplane {
    channels: usize,
    rows: usize,
    columns: usize,
    values: Vec<f32>,
    planes: [PlaneAxes; 3],
    radius: f32,
}

impl Triplane {
    /// A triplane from its numbers, laid out `[3, channels, rows, columns]`, with `planes`' axes
    /// (TripoSR's are [`PlaneAxes::TRIPOSR`]) over −radius..radius.
    pub fn new(
        channels: usize,
        rows: usize,
        columns: usize,
        values: Vec<f32>,
        planes: [PlaneAxes; 3],
        radius: f32,
    ) -> Result<Triplane, FieldError> {
        if channels == 0 || rows == 0 || columns == 0 {
            return Err(FieldError::Mismatch(format!(
                "a triplane needs at least one channel, row and column, not {channels}×{rows}×{columns}"
            )));
        }
        let count = [3, channels, rows, columns]
            .iter()
            .try_fold(1usize, |n, &d| n.checked_mul(d));
        if count != Some(values.len()) {
            return Err(FieldError::Mismatch(format!(
                "a 3×{channels}×{rows}×{columns} triplane needs {count:?} values, not {}",
                values.len()
            )));
        }
        if planes.iter().any(|p| p.columns == p.rows) {
            return Err(FieldError::Mismatch(format!(
                "a plane spans two different axes: {planes:?}"
            )));
        }
        if !(radius.is_finite() && radius > 0.0) {
            return Err(FieldError::Mismatch(format!(
                "radius {radius}; a positive number"
            )));
        }
        Ok(Triplane {
            channels,
            rows,
            columns,
            values,
            planes,
            radius,
        })
    }

    /// A triplane from its manifest (`spec/formats/triplane.schema.json`) and its sidecar's
    /// bytes.
    pub fn from_manifest(json: &str, sidecar: &[u8]) -> Result<Triplane, FieldError> {
        let manifest: TriplaneManifest = format::parse(json, TRIPLANE_FORMAT)?;
        manifest.sampling.check()?;
        check_up_axis(&manifest.up_axis)?;
        let [planes, channels, rows, columns] = manifest.shape;
        if planes != 3 {
            return Err(FieldError::Manifest(format!(
                "{planes} planes; a triplane has 3"
            )));
        }
        let mut axes = PlaneAxes::TRIPOSR;
        for (axis, plane) in axes.iter_mut().zip(&manifest.planes) {
            *axis = PlaneAxes {
                columns: ModelAxis::parse(&plane.columns)?,
                rows: ModelAxis::parse(&plane.rows)?,
            };
        }
        let tensor = SafeTensors::parse(sidecar)?.tensor(&manifest.data.tensor)?;
        manifest.dtype.check(tensor.dtype, "the triplane")?;
        if tensor.shape != manifest.shape {
            return Err(FieldError::Mismatch(format!(
                "the manifest says shape {:?}, the sidecar holds {:?}",
                manifest.shape, tensor.shape
            )));
        }
        Triplane::new(
            channels,
            rows,
            columns,
            tensor.values,
            axes,
            manifest.radius as f32,
        )
    }

    /// A triplane from its manifest file, with the sidecar it names beside it.
    pub fn load(manifest: &Path) -> Result<Triplane, FieldError> {
        let (json, sidecar) = format::read_with_sidecar(manifest)?;
        Triplane::from_manifest(&json, &sidecar)
    }

    /// Channels per plane.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Rows per plane.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Columns per plane.
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// The numbers, `[3, channels, rows, columns]`.
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// Each plane's axes.
    pub fn planes(&self) -> [PlaneAxes; 3] {
        self.planes
    }

    /// The half-size of the space the planes span.
    pub fn radius(&self) -> f32 {
        self.radius
    }

    /// The three planes' samples at `g`, a point already scaled to −1..1, written to `out`
    /// plane by plane: `out[p · C + c]`. As `grid_sample` computes them, in `f32`.
    pub(crate) fn sample_into(&self, g: [f32; 3], out: &mut [f32]) {
        let (w, h, c) = (self.columns, self.rows, self.channels);
        for (p, axes) in self.planes.iter().enumerate() {
            // grid_sampler_compute_source_index with align_corners false.
            let ix = ((g[axes.columns.index()] + 1.0) * w as f32 - 1.0) / 2.0;
            let iy = ((g[axes.rows.index()] + 1.0) * h as f32 - 1.0) / 2.0;
            let (ix_nw, iy_nw) = (ix.floor(), iy.floor());
            let (ix_se, iy_se) = (ix_nw + 1.0, iy_nw + 1.0);
            let nw = (ix_se - ix) * (iy_se - iy);
            let ne = (ix - ix_nw) * (iy_se - iy);
            let sw = (ix_se - ix) * (iy - iy_nw);
            let se = (ix - ix_nw) * (iy - iy_nw);
            let tap = |x: f32, y: f32| -> Option<usize> {
                (x >= 0.0 && y >= 0.0 && x < w as f32 && y < h as f32)
                    .then(|| y as usize * w + x as usize)
            };
            let taps = [
                (tap(ix_nw, iy_nw), nw),
                (tap(ix_se, iy_nw), ne),
                (tap(ix_nw, iy_se), sw),
                (tap(ix_se, iy_se), se),
            ];
            let plane = &self.values[p * c * h * w..(p + 1) * c * h * w];
            for channel in 0..c {
                let texels = &plane[channel * h * w..(channel + 1) * h * w];
                let mut value = 0.0f32;
                for (at, weight) in taps {
                    if let Some(at) = at {
                        value += texels[at] * weight;
                    }
                }
                out[p * c + channel] = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Triplane {
        // One channel, 2×2 per plane: texel (row, column) holds 10 · plane + 2 · row + column.
        let values = (0..3)
            .flat_map(|p| (0..4).map(move |t| (10 * p + 2 * (t / 2) + t % 2) as f32))
            .collect();
        Triplane::new(1, 2, 2, values, PlaneAxes::TRIPOSR, 1.0).unwrap()
    }

    #[test]
    fn texel_centers_read_their_texel() {
        let plane = ramp();
        let mut out = [0.0; 3];
        // Texel centers sit at ±0.5 with align_corners false.
        plane.sample_into([0.5, -0.5, 0.5], &mut out);
        // Plane 0 (x, y): column 1, row 0. Plane 1 (x, z): column 1, row 1. Plane 2 (y, z):
        // column 0, row 1.
        assert_eq!(out, [1.0, 13.0, 22.0]);
    }

    #[test]
    fn the_middle_averages_and_the_edge_fades_to_zero() {
        let plane = ramp();
        let mut out = [0.0; 3];
        plane.sample_into([0.0, 0.0, 0.0], &mut out);
        assert_eq!(out, [1.5, 11.5, 21.5]);
        // At −1 the taps are half outside on each axis: a quarter of texel (0, 0).
        plane.sample_into([-1.0, -1.0, -1.0], &mut out);
        assert_eq!(out, [0.0, 2.5, 5.0]);
    }

    #[test]
    fn bad_shapes_are_refused() {
        assert!(Triplane::new(1, 2, 2, vec![0.0; 11], PlaneAxes::TRIPOSR, 1.0).is_err());
        assert!(Triplane::new(1, 2, 2, vec![0.0; 12], PlaneAxes::TRIPOSR, 0.0).is_err());
        let same = PlaneAxes {
            columns: ModelAxis::X,
            rows: ModelAxis::X,
        };
        assert!(Triplane::new(1, 2, 2, vec![0.0; 12], [same; 3], 1.0).is_err());
    }
}
