// SPDX-License-Identifier: MPL-2.0
//! A grid of samples to mesh: decoded from a triplane, or handed over ready.

use std::path::Path;

use sampo3d_mesh::{IsoGrid, Mesh, Samples};

use crate::format::{self, FIELD_GRID_FORMAT, GridManifest, check_up_axis};
use crate::safetensors::SafeTensors;
use crate::{FieldError, Inside};

/// What a grid's numbers are, as its manifest says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Quantity {
    /// A density: inside is greater.
    Density,
    /// A signed distance: negative inside, so inside is less.
    SignedDistance,
}

/// Samples on a grid: `values[(i · ny + j) · nz + k]` is the sample at
/// `min + (i, j, k) · (max − min) / (shape − 1)`, the surface where they cross `iso_level`.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldGrid {
    shape: [usize; 3],
    min: [f64; 3],
    max: [f64; 3],
    values: Vec<f32>,
    iso_level: f32,
    inside: Inside,
}

impl FieldGrid {
    /// A grid from its samples, z fastest.
    pub fn new(
        shape: [usize; 3],
        min: [f64; 3],
        max: [f64; 3],
        values: Vec<f32>,
        iso_level: f32,
        inside: Inside,
    ) -> Result<FieldGrid, FieldError> {
        let grid = FieldGrid {
            shape,
            min,
            max,
            values,
            iso_level,
            inside,
        };
        grid.iso_grid().check()?;
        Ok(grid)
    }

    /// A grid from its manifest (`spec/formats/field-grid.schema.json`) and its sidecar's bytes.
    pub fn from_manifest(json: &str, sidecar: &[u8]) -> Result<FieldGrid, FieldError> {
        let manifest: GridManifest = format::parse(json, FIELD_GRID_FORMAT)?;
        check_up_axis(&manifest.up_axis)?;
        let inside = match manifest.inside.as_str() {
            "greater" => Inside::Greater,
            "less" => Inside::Less,
            other => {
                return Err(FieldError::Manifest(format!(
                    "inside {other}; greater or less"
                )));
            }
        };
        let quantity = match manifest.quantity.as_str() {
            "density" => Quantity::Density,
            "signedDistance" => Quantity::SignedDistance,
            other => {
                return Err(FieldError::Manifest(format!(
                    "quantity {other}; density or signedDistance"
                )));
            }
        };
        let expected = match quantity {
            Quantity::Density => Inside::Greater,
            Quantity::SignedDistance => Inside::Less,
        };
        if inside != expected {
            return Err(FieldError::Mismatch(format!(
                "a {quantity:?} grid is inside where it's {expected:?}, but the manifest says {inside:?}"
            )));
        }
        let tensor = SafeTensors::parse(sidecar)?.tensor(&manifest.data.tensor)?;
        manifest.dtype.check(tensor.dtype, "the grid")?;
        if tensor.shape != manifest.shape {
            return Err(FieldError::Mismatch(format!(
                "the manifest says shape {:?}, the sidecar holds {:?}",
                manifest.shape, tensor.shape
            )));
        }
        FieldGrid::new(
            manifest.shape,
            manifest.bounds.min,
            manifest.bounds.max,
            tensor.values,
            manifest.iso_level,
            inside,
        )
    }

    /// A grid from its manifest file, with the sidecar it names beside it.
    pub fn load(manifest: &Path) -> Result<FieldGrid, FieldError> {
        let (json, sidecar) = format::read_manifest(manifest)?;
        FieldGrid::from_manifest(&json, &sidecar)
    }

    /// Samples along x, y and z.
    pub fn shape(&self) -> [usize; 3] {
        self.shape
    }

    /// Where sample (0, 0, 0) sits.
    pub fn min(&self) -> [f64; 3] {
        self.min
    }

    /// Where the last sample sits.
    pub fn max(&self) -> [f64; 3] {
        self.max
    }

    /// The samples, z fastest.
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// Where the surface is.
    pub fn iso_level(&self) -> f32 {
        self.iso_level
    }

    /// Which side of the level is inside.
    pub fn inside(&self) -> Inside {
        self.inside
    }

    /// The same samples with the surface at another level.
    pub fn with_iso_level(mut self, iso_level: f32) -> Result<FieldGrid, FieldError> {
        if !iso_level.is_finite() {
            return Err(FieldError::BadOption(format!(
                "iso level {iso_level}; a finite number"
            )));
        }
        self.iso_level = iso_level;
        Ok(self)
    }

    /// The grid borrowed, as the mesher reads it.
    pub fn view(&self) -> FieldGridView<'_> {
        FieldGridView {
            shape: self.shape,
            min: self.min,
            max: self.max,
            samples: Samples::F32(&self.values),
            iso_level: self.iso_level,
            inside: self.inside,
        }
    }

    fn iso_grid(&self) -> IsoGrid<'_> {
        self.view().iso_grid()
    }

    /// The closed surface where the samples cross the level (marching cubes over the grid
    /// padded with empty space), in the grid's units, Z up. [`FieldError::NoSurface`] when
    /// nothing is inside.
    pub fn mesh(&self) -> Result<Mesh, FieldError> {
        self.view().mesh()
    }
}

/// A grid whose samples the host holds, borrowed for one mesh (h3ckman/sampo-3d#94):
/// [`FieldGrid::view`] of an owned one, or [`FieldGridView::new`] over the host's memory, 32-bit
/// or 16-bit, read in place. A 16-bit grid is widened as it's read, so it meshes exactly as the
/// same grid widened first.
#[derive(Clone, Copy, Debug)]
pub struct FieldGridView<'a> {
    shape: [usize; 3],
    min: [f64; 3],
    max: [f64; 3],
    samples: Samples<'a>,
    iso_level: f32,
    inside: Inside,
}

impl<'a> FieldGridView<'a> {
    /// The host's samples, z fastest: the same checks as [`FieldGrid::new`].
    pub fn new(
        shape: [usize; 3],
        min: [f64; 3],
        max: [f64; 3],
        samples: Samples<'a>,
        iso_level: f32,
        inside: Inside,
    ) -> Result<FieldGridView<'a>, FieldError> {
        let view = FieldGridView {
            shape,
            min,
            max,
            samples,
            iso_level,
            inside,
        };
        view.iso_grid().check()?;
        Ok(view)
    }

    /// Samples along x, y and z.
    pub fn shape(&self) -> [usize; 3] {
        self.shape
    }

    /// The samples, z fastest, in the host's type.
    pub fn samples(&self) -> Samples<'a> {
        self.samples
    }

    /// Where the surface is.
    pub fn iso_level(&self) -> f32 {
        self.iso_level
    }

    /// The same samples with the surface at another level.
    pub fn with_iso_level(mut self, iso_level: f32) -> Result<FieldGridView<'a>, FieldError> {
        if !iso_level.is_finite() {
            return Err(FieldError::BadOption(format!(
                "iso level {iso_level}; a finite number"
            )));
        }
        self.iso_level = iso_level;
        Ok(self)
    }

    fn iso_grid(&self) -> IsoGrid<'a> {
        IsoGrid {
            values: self.samples,
            shape: self.shape,
            min: self.min,
            max: self.max,
            level: self.iso_level,
            inside: self.inside,
        }
    }

    /// The closed surface where the samples cross the level: as [`FieldGrid::mesh`].
    pub fn mesh(&self) -> Result<Mesh, FieldError> {
        let mesh = Mesh::isosurface(&self.iso_grid())?;
        if mesh.is_empty() {
            return Err(FieldError::NoSurface);
        }
        Ok(mesh)
    }
}
