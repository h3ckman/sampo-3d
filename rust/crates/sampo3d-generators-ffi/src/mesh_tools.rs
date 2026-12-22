// SPDX-License-Identifier: MPL-2.0
//! The mesh tools (sampo3d-mesh) through UniFFI: repair, plane cut, base suggestion, decimate,
//! scale, units and centering, and `MeshRecipe` replay. Meshes cross as flat arrays (three
//! `f32` per position, three `u32` per triangle); a recipe crosses as its JSON file. Long tools
//! take a [`CancelHandle`]. No panic crosses the boundary.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use sampo3d_mesh::{
    Axis, Cancelled, CutReport, Health, Mesh, Plane, Recipe, RecipeError, RepairOptions,
    RepairReport, SourceUnits, SourceUpAxis,
};

use crate::{CancelHandle, panic_reason};

/// A mesh as flat arrays: x, y, z per position (millimeters, Z up) and three indices per
/// triangle, counterclockwise seen from outside.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct ToolMesh {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
}

/// Why a mesh tool made nothing.
#[derive(uniffi::Error, Clone, Debug, PartialEq)]
pub enum MeshToolError {
    /// The arrays aren't a mesh: positions not in threes, or an index past the positions.
    BadMesh { reason: String },
    /// A value the tool can't use (a plane with a zero normal, a scale of 0).
    BadValue { reason: String },
    /// The recipe isn't format-1 JSON this core can replay.
    BadRecipe { reason: String },
    /// The [`CancelHandle`] was cancelled.
    Cancelled,
    /// The core panicked; a bug in the core, never in the mesh.
    Panicked { reason: String },
}

impl std::fmt::Display for MeshToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MeshToolError::BadMesh { reason } => write!(f, "not a mesh: {reason}"),
            MeshToolError::BadValue { reason } => write!(f, "bad value: {reason}"),
            MeshToolError::BadRecipe { reason } => write!(f, "bad recipe: {reason}"),
            MeshToolError::Cancelled => write!(f, "cancelled"),
            MeshToolError::Panicked { reason } => write!(f, "the core panicked: {reason}"),
        }
    }
}

impl std::error::Error for MeshToolError {}

impl From<Cancelled> for MeshToolError {
    fn from(_: Cancelled) -> MeshToolError {
        MeshToolError::Cancelled
    }
}

/// [`sampo3d_mesh::Health`].
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolHealth {
    pub boundary_edges: u64,
    pub non_manifold_edges: u64,
    pub misoriented_edges: u64,
    pub components: u64,
}

/// [`sampo3d_mesh::RepairOptions`].
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq)]
pub struct ToolRepairOptions {
    pub weld_tolerance: f64,
    pub minimum_component_share: f64,
    pub fill_holes: bool,
}

/// [`sampo3d_mesh::RepairReport`].
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolRepairReport {
    pub welded_vertices: u64,
    pub removed_faces: u64,
    pub removed_components: u64,
    pub flipped_faces: u64,
    pub filled_holes: u64,
    pub added_faces: u64,
    pub health: ToolHealth,
}

/// A repaired mesh and what changed.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct RepairedMesh {
    pub mesh: ToolMesh,
    pub report: ToolRepairReport,
}

/// A plane: a point on it and its normal (towards the kept side), x, y and z each.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct ToolPlane {
    pub point: Vec<f64>,
    pub normal: Vec<f64>,
}

/// [`sampo3d_mesh::CutReport`].
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq)]
pub struct ToolCutReport {
    pub capped_loops: u64,
    pub open_loops: u64,
    pub cap_area: f64,
}

/// A cut mesh and what the cut did.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct CutMesh {
    pub mesh: ToolMesh,
    pub report: ToolCutReport,
}

/// [`sampo3d_mesh::Axis`].
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolAxis {
    X,
    Y,
    Z,
}

/// [`sampo3d_mesh::SourceUpAxis`].
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolUpAxis {
    Y,
    Z,
}

fn mesh_in(mesh: &ToolMesh) -> Result<Mesh, MeshToolError> {
    if !mesh.positions.len().is_multiple_of(3) {
        return Err(MeshToolError::BadMesh {
            reason: format!(
                "{} position numbers is not a whole number of points",
                mesh.positions.len()
            ),
        });
    }
    let positions = mesh
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    Mesh::from_flat(positions, &mesh.indices).map_err(|e| MeshToolError::BadMesh {
        reason: e.to_string(),
    })
}

fn mesh_out(mesh: &Mesh) -> ToolMesh {
    ToolMesh {
        positions: mesh.positions.iter().flatten().copied().collect(),
        indices: mesh.flat_indices(),
    }
}

fn health_out(h: Health) -> ToolHealth {
    ToolHealth {
        boundary_edges: h.boundary_edges as u64,
        non_manifold_edges: h.non_manifold_edges as u64,
        misoriented_edges: h.misoriented_edges as u64,
        components: h.components as u64,
    }
}

fn report_out(r: RepairReport) -> ToolRepairReport {
    ToolRepairReport {
        welded_vertices: r.welded_vertices as u64,
        removed_faces: r.removed_faces as u64,
        removed_components: r.removed_components as u64,
        flipped_faces: r.flipped_faces as u64,
        filled_holes: r.filled_holes as u64,
        added_faces: r.added_faces as u64,
        health: health_out(r.health),
    }
}

fn three(v: &[f64], what: &str) -> Result<[f64; 3], MeshToolError> {
    <[f64; 3]>::try_from(v).map_err(|_| MeshToolError::BadValue {
        reason: format!("a plane's {what} needs three numbers, not {}", v.len()),
    })
}

fn plane_in(plane: &ToolPlane) -> Result<Plane, MeshToolError> {
    let (point, normal) = (
        three(&plane.point, "point")?,
        three(&plane.normal, "normal")?,
    );
    Plane::new(point, normal).ok_or_else(|| MeshToolError::BadValue {
        reason: "a plane needs a finite point and a normal that isn't zero".to_owned(),
    })
}

fn plane_out(plane: Plane) -> ToolPlane {
    ToolPlane {
        point: plane.point().to_vec(),
        normal: plane.normal().to_vec(),
    }
}

fn finite_positive(value: f64, what: &str) -> Result<f64, MeshToolError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(MeshToolError::BadValue {
            reason: format!("{what} {value} is not a finite number above 0"),
        })
    }
}

/// Runs `work`, turning a panic into [`MeshToolError::Panicked`].
fn guarded<T>(work: impl FnOnce() -> Result<T, MeshToolError>) -> Result<T, MeshToolError> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|payload| {
        Err(MeshToolError::Panicked {
            reason: panic_reason(payload),
        })
    })
}

/// Edge counts and pieces: whether a slicer can fill it.
#[uniffi::export]
pub fn mesh_health(mesh: ToolMesh) -> Result<ToolHealth, MeshToolError> {
    guarded(|| Ok(health_out(mesh_in(&mesh)?.health())))
}

/// Welded, cleaned, oriented outward and closed.
#[uniffi::export]
pub fn mesh_repair(
    mesh: ToolMesh,
    options: ToolRepairOptions,
    cancel: Arc<CancelHandle>,
) -> Result<RepairedMesh, MeshToolError> {
    guarded(|| {
        let options = RepairOptions {
            weld_tolerance: options.weld_tolerance,
            minimum_component_share: options.minimum_component_share,
            fill_holes: options.fill_holes,
        };
        let (mesh, report) = mesh_in(&mesh)?.repaired_until(&options, &|| cancel.is_cancelled())?;
        Ok(RepairedMesh {
            mesh: mesh_out(&mesh),
            report: report_out(report),
        })
    })
}

/// The part on the normal's side of `plane`, capped flat.
#[uniffi::export]
pub fn mesh_cut(
    mesh: ToolMesh,
    plane: ToolPlane,
    cancel: Arc<CancelHandle>,
) -> Result<CutMesh, MeshToolError> {
    guarded(|| {
        let (mesh, report): (Mesh, CutReport) =
            mesh_in(&mesh)?.cut_until(&plane_in(&plane)?, &|| cancel.is_cancelled())?;
        Ok(CutMesh {
            mesh: mesh_out(&mesh),
            report: ToolCutReport {
                capped_loops: report.capped_loops as u64,
                open_loops: report.open_loops as u64,
                cap_area: report.cap_area,
            },
        })
    })
}

/// Where to cut for a flat base: the lowest flat region.
#[uniffi::export]
pub fn mesh_suggested_base(
    mesh: ToolMesh,
    clearance: f64,
    fallback_share: f64,
) -> Result<ToolPlane, MeshToolError> {
    guarded(|| {
        if !(clearance.is_finite() && fallback_share.is_finite()) {
            return Err(MeshToolError::BadValue {
                reason: "clearance and fallback share must be finite".to_owned(),
            });
        }
        Ok(plane_out(
            mesh_in(&mesh)?.suggested_base(clearance, fallback_share),
        ))
    })
}

/// Fewer triangles, the shape kept, down to about `target_triangles`.
#[uniffi::export]
pub fn mesh_decimate(
    mesh: ToolMesh,
    target_triangles: u64,
    cancel: Arc<CancelHandle>,
) -> Result<ToolMesh, MeshToolError> {
    guarded(|| {
        let target = usize::try_from(target_triangles).unwrap_or(usize::MAX);
        let mesh = mesh_in(&mesh)?.decimated_until(target, &|| cancel.is_cancelled())?;
        Ok(mesh_out(&mesh))
    })
}

/// Grown or shrunk by `factor` about the center of its footprint at its base.
#[uniffi::export]
pub fn mesh_scale(mesh: ToolMesh, factor: f64) -> Result<ToolMesh, MeshToolError> {
    guarded(|| {
        let factor = finite_positive(factor, "scale")?;
        Ok(mesh_out(&mesh_in(&mesh)?.scaled(factor)))
    })
}

/// The factor that makes the bounding box `target_mm` long along `axis`, if there is one.
#[uniffi::export]
pub fn mesh_scale_factor(
    mesh: ToolMesh,
    target_mm: f64,
    axis: ToolAxis,
) -> Result<Option<f64>, MeshToolError> {
    guarded(|| {
        let axis = match axis {
            ToolAxis::X => Axis::X,
            ToolAxis::Y => Axis::Y,
            ToolAxis::Z => Axis::Z,
        };
        Ok(mesh_in(&mesh)?.scale_factor(target_mm, axis))
    })
}

/// From a source in `meters_per_unit` with `up_axis` up to millimeters, Z up.
#[uniffi::export]
pub fn mesh_convert_units(
    mesh: ToolMesh,
    meters_per_unit: f64,
    up_axis: ToolUpAxis,
) -> Result<ToolMesh, MeshToolError> {
    guarded(|| {
        let units = SourceUnits {
            meters_per_unit: finite_positive(meters_per_unit, "meters per unit")?,
            up_axis: match up_axis {
                ToolUpAxis::Y => SourceUpAxis::Y,
                ToolUpAxis::Z => SourceUpAxis::Z,
            },
        };
        Ok(mesh_out(&mesh_in(&mesh)?.converted(&units)))
    })
}

/// Standing on Z = 0, its footprint centered on the origin.
#[uniffi::export]
pub fn mesh_center_on_bed(mesh: ToolMesh) -> Result<ToolMesh, MeshToolError> {
    guarded(|| Ok(mesh_out(&mesh_in(&mesh)?.centered_on_bed())))
}

/// Replays a `MeshRecipe` (its JSON file, format 1) on the source mesh, in its own units.
#[uniffi::export]
pub fn recipe_apply(
    recipe_json: String,
    source: ToolMesh,
    cancel: Arc<CancelHandle>,
) -> Result<ToolMesh, MeshToolError> {
    guarded(|| {
        let recipe: Recipe =
            serde_json::from_str(&recipe_json).map_err(|e| MeshToolError::BadRecipe {
                reason: e.to_string(),
            })?;
        let mesh = recipe
            .apply_until(&mesh_in(&source)?, &|| cancel.is_cancelled())
            .map_err(|e| match e {
                RecipeError::Cancelled => MeshToolError::Cancelled,
                other => MeshToolError::BadRecipe {
                    reason: other.to_string(),
                },
            })?;
        Ok(mesh_out(&mesh))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> ToolMesh {
        mesh_out(&Mesh::axis_box([0.0; 3], [10.0; 3]))
    }

    #[test]
    fn tools_cross_and_report() {
        let health = mesh_health(cube()).unwrap();
        assert_eq!(health.components, 1);
        assert_eq!(health.boundary_edges, 0);
        let plane = ToolPlane {
            point: vec![0.0, 0.0, 2.5],
            normal: vec![0.0, 0.0, 1.0],
        };
        let cut = mesh_cut(cube(), plane, CancelHandle::new()).unwrap();
        assert_eq!(cut.report.capped_loops, 1);
        assert!((cut.report.cap_area - 100.0).abs() < 1e-9);
        let options = ToolRepairOptions {
            weld_tolerance: 0.001,
            minimum_component_share: 0.01,
            fill_holes: true,
        };
        let repaired = mesh_repair(cut.mesh, options, CancelHandle::new()).unwrap();
        assert_eq!(repaired.report.health.boundary_edges, 0);
        let factor = mesh_scale_factor(cube(), 20.0, ToolAxis::X).unwrap();
        assert_eq!(factor, Some(2.0));
        assert_eq!(mesh_scale_factor(cube(), -1.0, ToolAxis::X).unwrap(), None);
        let base = mesh_suggested_base(cube(), 0.2, 0.01).unwrap();
        assert_eq!(base.normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn bad_input_is_an_error_not_a_panic() {
        let broken = ToolMesh {
            positions: vec![0.0; 7],
            indices: vec![0, 1, 2],
        };
        assert!(matches!(
            mesh_health(broken),
            Err(MeshToolError::BadMesh { .. })
        ));
        let out_of_range = ToolMesh {
            positions: vec![0.0; 9],
            indices: vec![0, 1, 3],
        };
        assert!(matches!(
            mesh_health(out_of_range),
            Err(MeshToolError::BadMesh { .. })
        ));
        let flat = ToolPlane {
            point: vec![0.0; 3],
            normal: vec![0.0; 3],
        };
        assert!(matches!(
            mesh_cut(cube(), flat, CancelHandle::new()),
            Err(MeshToolError::BadValue { .. })
        ));
        assert!(matches!(
            mesh_scale(cube(), 0.0),
            Err(MeshToolError::BadValue { .. })
        ));
        assert!(matches!(
            mesh_convert_units(cube(), f64::NAN, ToolUpAxis::Y),
            Err(MeshToolError::BadValue { .. })
        ));
        assert!(matches!(
            recipe_apply("{}".into(), cube(), CancelHandle::new()),
            Err(MeshToolError::BadRecipe { .. })
        ));
    }

    #[test]
    fn a_recipe_replays_and_a_cancelled_one_stops() {
        let json = r#"{"format":1,"operations":[{"op":"scale","factor":2},{"op":"centerOnBed"}],
            "source":{"file":"a.usdz","capture":"photos","detail":"full","reconstructedOn":"mac"}}"#;
        let out = recipe_apply(json.into(), cube(), CancelHandle::new()).unwrap();
        let mesh = mesh_in(&out).unwrap();
        let b = mesh.bounds().unwrap();
        assert_eq!(b.min, [-10.0, -10.0, 0.0]);
        assert_eq!(b.max, [10.0, 10.0, 20.0]);
        let cancel = CancelHandle::new();
        cancel.cancel();
        assert_eq!(
            recipe_apply(json.into(), cube(), cancel.clone()),
            Err(MeshToolError::Cancelled)
        );
        // Under the budget, decimation returns the mesh as it is.
        assert_eq!(mesh_decimate(cube(), 100, cancel), Ok(cube()));
    }
}
