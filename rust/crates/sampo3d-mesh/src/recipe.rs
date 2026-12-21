// SPDX-License-Identifier: MPL-2.0
//! `MeshRecipe` format 1 (forge-ios `spec/mesh-recipe.schema.json`): the steps from a scan to a
//! printable mesh, replayed in order.

use crate::cut::Plane;
use crate::repair::RepairOptions;
use crate::soup::Soup;
use crate::transform::{Axis, SourceUnits};
use crate::{Cancelled, Mesh, Stop};

/// The recipe format this core reads and writes.
pub const RECIPE_FORMAT: u32 = 1;

/// Why a scale was chosen: the dimension it was matched to.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScaleReference {
    /// The bounding-box extent that was matched.
    pub axis: Axis,
    /// The length it was matched to, in millimeters.
    #[cfg_attr(feature = "serde", serde(rename = "targetMM"))]
    pub target_mm: f64,
    /// The capture's dimension, when the length came from one (its id).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub dimension: Option<String>,
    /// That reading's source (`typed`, `lidar`, …).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub source: Option<String>,
}

/// One step from a scan to a printable mesh.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "op", rename_all = "camelCase"))]
pub enum Operation {
    /// From the source's units and up axis to millimeters, Z up.
    ConvertUnits {
        /// The source's units and up axis.
        units: SourceUnits,
    },
    /// Weld, clean, orient and close ([`Mesh::repaired`]).
    Repair {
        /// How hard to repair.
        options: RepairOptions,
    },
    /// Collapse edges down to about this many triangles ([`Mesh::decimated`]).
    #[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
    Decimate {
        /// The triangle budget.
        target_triangles: usize,
    },
    /// Cut away what's below the plane and cap it flat ([`Mesh::cut`]).
    PlaneCut {
        /// The plane; its normal points to the kept side.
        plane: Plane,
        /// Whether the core suggested the plane and the person kept it.
        #[cfg_attr(feature = "serde", serde(default))]
        suggested: bool,
    },
    /// Grow or shrink evenly ([`Mesh::scaled`]).
    Scale {
        /// The factor, more than 0.
        factor: f64,
        /// What it was matched to.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        reference: Option<ScaleReference>,
    },
    /// Stand it on Z = 0, centered on the origin ([`Mesh::centered_on_bed`]).
    CenterOnBed,
}

impl Operation {
    /// The step's name as the recipe file writes it (`op`).
    pub fn name(&self) -> &'static str {
        match self {
            Operation::ConvertUnits { .. } => "convertUnits",
            Operation::Repair { .. } => "repair",
            Operation::Decimate { .. } => "decimate",
            Operation::PlaneCut { .. } => "planeCut",
            Operation::Scale { .. } => "scale",
            Operation::CenterOnBed => "centerOnBed",
        }
    }

    fn problem(&self) -> Option<RecipeError> {
        match self {
            Operation::ConvertUnits { units }
                if !(units.meters_per_unit.is_finite() && units.meters_per_unit > 0.0) =>
            {
                Some(RecipeError::BadValue {
                    op: "convertUnits",
                    what: "metersPerUnit is not a finite number above 0",
                })
            }
            Operation::Repair { options }
                if !(options.weld_tolerance.is_finite()
                    && options.minimum_component_share.is_finite()) =>
            {
                Some(RecipeError::BadValue {
                    op: "repair",
                    what: "a repair option is not a finite number",
                })
            }
            Operation::Scale { factor, .. } if !(factor.is_finite() && *factor > 0.0) => {
                Some(RecipeError::BadValue {
                    op: "scale",
                    what: "factor is not a finite number above 0",
                })
            }
            _ => None,
        }
    }

    fn apply(&self, mesh: Soup, stop: Stop<'_>) -> Result<Soup, Cancelled> {
        Ok(match self {
            Operation::ConvertUnits { units } => mesh.converted(units),
            Operation::Repair { options } => mesh.repaired(options, stop)?.0,
            Operation::Decimate { target_triangles } => mesh.decimated(*target_triangles, stop)?,
            Operation::PlaneCut { plane, .. } => mesh.cut(plane, stop)?.0,
            Operation::Scale { factor, .. } => mesh.scaled(*factor),
            Operation::CenterOnBed => mesh.centered_on_bed(),
        })
    }
}

/// A recipe's steps, which the core replays. The file's `source`, `outputs` and `provenance`
/// are the app's and aren't read here.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Recipe {
    /// The file's format; this core reads [`RECIPE_FORMAT`] and older.
    pub format: u32,
    /// Every step, in order.
    pub operations: Vec<Operation>,
}

/// Why a recipe can't be replayed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecipeError {
    /// The recipe is newer than this core reads.
    UnsupportedFormat(u32),
    /// A step's values make no mesh.
    BadValue {
        /// The step's name.
        op: &'static str,
        /// What's wrong.
        what: &'static str,
    },
    /// The caller asked to stop.
    Cancelled,
}

impl std::fmt::Display for RecipeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecipeError::UnsupportedFormat(n) => write!(
                f,
                "recipe format {n} is newer than this core reads ({RECIPE_FORMAT})"
            ),
            RecipeError::BadValue { op, what } => write!(f, "{op}: {what}"),
            RecipeError::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for RecipeError {}

impl From<Cancelled> for RecipeError {
    fn from(_: Cancelled) -> RecipeError {
        RecipeError::Cancelled
    }
}

impl Recipe {
    /// A recipe of these steps, in the current format.
    pub fn new(operations: Vec<Operation>) -> Recipe {
        Recipe {
            format: RECIPE_FORMAT,
            operations,
        }
    }

    /// Whether this core can replay it: a format it reads, and steps whose values make a mesh.
    pub fn validate(&self) -> Result<(), RecipeError> {
        if self.format == 0 || self.format > RECIPE_FORMAT {
            return Err(RecipeError::UnsupportedFormat(self.format));
        }
        match self.operations.iter().find_map(Operation::problem) {
            Some(problem) => Err(problem),
            None => Ok(()),
        }
    }

    /// Runs every step on the source mesh, as read from the source file in its own units.
    /// The steps run in `f64`; the result is rounded to `f32` once.
    pub fn apply(&self, source: &Mesh) -> Result<Mesh, RecipeError> {
        self.apply_until(source, &|| false)
    }

    /// [`Recipe::apply`], stopping with [`RecipeError::Cancelled`] once `stop` returns true.
    pub fn apply_until(&self, source: &Mesh, stop: Stop<'_>) -> Result<Mesh, RecipeError> {
        self.validate()?;
        let mut mesh = Soup::from_mesh(source);
        for op in &self.operations {
            if stop() {
                return Err(RecipeError::Cancelled);
            }
            mesh = op.apply(mesh, stop)?;
        }
        Ok(mesh.to_mesh())
    }
}
