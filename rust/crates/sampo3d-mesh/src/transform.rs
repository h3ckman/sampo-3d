// SPDX-License-Identifier: MPL-2.0
//! Units, axes, placing on the bed and uniform scale.

use crate::soup::{Soup, V3, add, mul, sub};

/// The axis a source file calls up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SourceUpAxis {
    /// Y up, as USD and Object Capture write.
    #[cfg_attr(feature = "serde", serde(rename = "Y"))]
    Y,
    /// Z up, as printing formats are.
    #[cfg_attr(feature = "serde", serde(rename = "Z"))]
    Z,
}

/// Where a mesh's numbers came from: the length of one unit in meters and the up axis, as the
/// file states them (USD's `metersPerUnit` and `upAxis`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct SourceUnits {
    /// Meters per source unit.
    pub meters_per_unit: f64,
    /// The source's up axis.
    pub up_axis: SourceUpAxis,
}

impl SourceUnits {
    /// USD's own fallbacks when a stage doesn't say: centimeters, Y up.
    pub const USD_FALLBACK: SourceUnits = SourceUnits {
        meters_per_unit: 0.01,
        up_axis: SourceUpAxis::Y,
    };
    /// What Object Capture and `PhotogrammetrySession` write: meters, Y up.
    pub const OBJECT_CAPTURE: SourceUnits = SourceUnits {
        meters_per_unit: 1.0,
        up_axis: SourceUpAxis::Y,
    };

    /// Millimeters per source unit.
    pub fn millimeters_per_unit(&self) -> f64 {
        self.meters_per_unit * 1000.0
    }

    /// A source point in millimeters, Z up: scaled, and for a Y-up source turned a quarter
    /// about X so its up (+Y) becomes +Z and its front (+Z) becomes −Y. The turn keeps the
    /// handedness, so faces stay outward.
    pub fn to_print_space(&self, p: [f64; 3]) -> [f64; 3] {
        let mm = mul(p, self.millimeters_per_unit());
        match self.up_axis {
            SourceUpAxis::Z => mm,
            SourceUpAxis::Y => [mm[0], -mm[2], mm[1]],
        }
    }
}

/// An extent of a mesh's bounding box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Axis {
    /// Width, left to right.
    X,
    /// Depth, front to back.
    Y,
    /// Height.
    Z,
}

impl Axis {
    fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }
}

impl Soup {
    pub(crate) fn converted(&self, units: &SourceUnits) -> Soup {
        self.mapped(|p| units.to_print_space(p))
    }

    /// Moved so its footprint is centered on the origin and it rests on Z = 0.
    pub(crate) fn centered_on_bed(&self) -> Soup {
        let b = self.bounds();
        if b.is_empty() {
            return self.clone();
        }
        let c = b.center();
        let offset = [c[0], c[1], b.min[2]];
        self.mapped(|p| sub(p, offset))
    }

    /// Grown or shrunk by `factor` on every axis about the center of its footprint at its base,
    /// so it stays where it stands.
    pub(crate) fn scaled(&self, factor: f64) -> Soup {
        let b = self.bounds();
        let anchor: V3 = if b.is_empty() {
            [0.0; 3]
        } else {
            let c = b.center();
            [c[0], c[1], b.min[2]]
        };
        self.mapped(|p| add(anchor, mul(sub(p, anchor), factor)))
    }

    pub(crate) fn scale_factor(&self, target_mm: f64, axis: Axis) -> Option<f64> {
        let current = self.bounds().size()[axis.index()];
        (current > 0.0 && target_mm > 0.0 && target_mm.is_finite()).then(|| target_mm / current)
    }
}
