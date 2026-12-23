// SPDX-License-Identifier: MPL-2.0
//! The printable chain: an extracted surface at the height asked for, repaired, with a flat
//! base, standing on the bed. It chains `sampo3d-mesh`'s tools, as forge-ios's `PrintableScan`
//! does for a scan.

use sampo3d_mesh::{Axis, Bounds, CutReport, Mesh, RepairOptions, RepairReport};

use crate::FieldError;

/// Where the flat base goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BaseCut {
    /// No cut: the mesh keeps its own underside.
    None,
    /// [`Mesh::suggested_base`]: the lowest flat region, else `fallback_share` of the height
    /// above the bottom, cut `clearance_mm` above it.
    Suggested {
        /// Millimeters above the flat region (MeshKit's default: 0.2).
        clearance_mm: f64,
        /// The share of the height to cut when there's no flat region (MeshKit's: 0.01).
        fallback_share: f64,
    },
}

/// How to make a mesh printable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintOptions {
    /// The printed height, in millimeters: the mesh's Z extent at the end.
    pub height_mm: f64,
    /// The repair's settings, in millimeters (applied at the printed size).
    pub repair: RepairOptions,
    /// The flat base.
    pub base: BaseCut,
}

impl PrintOptions {
    /// `height_mm` tall, with a suggested base and the repair meant for an extracted surface:
    /// no welding (its vertices are shared already, and at a fine grid the scan default of
    /// 0.001 mm could merge crossing points the extraction keeps apart), the rest as for a scan.
    pub fn height(height_mm: f64) -> PrintOptions {
        PrintOptions {
            height_mm,
            repair: RepairOptions {
                weld_tolerance: 0.0,
                ..RepairOptions::default()
            },
            base: BaseCut::Suggested {
                clearance_mm: 0.2,
                fallback_share: 0.01,
            },
        }
    }
}

/// What the chain made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintableReport {
    /// Closed, manifold and consistently oriented: a solid a slicer can fill.
    pub closed: bool,
    /// Triangles in the result.
    pub triangle_count: usize,
    /// The result's bounds, in millimeters, Z up, standing on Z = 0.
    pub bounds: Bounds,
    /// What the repair changed.
    pub repair: RepairReport,
    /// What the base cut did; `None` without one.
    pub cut: Option<CutReport>,
}

/// `mesh` (any units, Z up) made printable: scaled to `options.height_mm`, repaired (so the
/// repair's tolerances are millimeters), cut flat at the base and scaled again so the height is
/// exact, then centered on the bed's origin, standing on Z = 0.
pub fn printable(
    mesh: &Mesh,
    options: &PrintOptions,
) -> Result<(Mesh, PrintableReport), FieldError> {
    let height = options.height_mm;
    if !(height.is_finite() && height > 0.0) {
        return Err(FieldError::BadOption(format!(
            "height {height} mm; a positive number"
        )));
    }
    let to_height = |mesh: &Mesh| -> Result<Mesh, FieldError> {
        let factor = mesh
            .scale_factor(height, Axis::Z)
            .ok_or(FieldError::NoSurface)?;
        Ok(mesh.scaled(factor))
    };
    let sized = to_height(mesh)?;
    let (repaired, repair) = sized.repaired(&options.repair);
    let (based, cut) = match options.base {
        BaseCut::None => (repaired, None),
        BaseCut::Suggested {
            clearance_mm,
            fallback_share,
        } => {
            let plane = repaired.suggested_base(clearance_mm, fallback_share);
            let (cut_mesh, report) = repaired.cut(&plane);
            (to_height(&cut_mesh)?, Some(report))
        }
    };
    let result = based.centered_on_bed();
    let bounds = result.bounds().ok_or(FieldError::NoSurface)?;
    let report = PrintableReport {
        closed: result.is_watertight(),
        triangle_count: result.triangle_count(),
        bounds,
        repair,
        cut,
    };
    Ok((result, report))
}
