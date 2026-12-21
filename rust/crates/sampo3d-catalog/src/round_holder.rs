// SPDX-License-Identifier: MPL-2.0
//! `round-holder`: Round Holder.

use sampo3d_generators::{Build, BuildError, Context, Finding, Generator, Parts};
use sampo3d_geometry::Solid;

/// The least room inside the cup above its floor, in millimeters.
pub const MIN_HOLDER_DEPTH: f64 = 1.0;

/// A round cup that holds something by its size.
///
/// The inside is `holds_diameter` plus `clearance` all round; the wall and the floor are both
/// `wall` thick; the cup is `height` tall overall. Both rounds are 96-gons with a vertex on +X.
/// One part, centered on X = Y = 0, standing on Z = 0.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "round-holder",
    version = 1,
    core = "1.0",
    title = "Round Holder",
    category = "organizers",
    summary = "A round cup that holds something by its size: a pen cup, a bottle or spray-can holder.",
    keywords = ["holder", "cup", "pot", "sleeve", "stand", "socket", "bottle", "can", "pen"],
    group(id = "inside", title = "Inside"),
    group(id = "strength", title = "Strength"),
    output(id = "holder", title = "Round Holder"),
    printing(orientation = "flat", supports = "none", color_changes = "none")
)]
pub struct RoundHolder {
    /// The diameter of what the cup holds.
    #[setting(group = "inside", title = "Holds Diameter", unit = "mm", range = 2.0..=300.0, default = 40.0, required)]
    pub holds_diameter: f64,
    /// The cup's height overall, floor included.
    #[setting(group = "inside", unit = "mm", range = 2.0..=300.0, default = 40.0, required)]
    pub height: f64,
    /// The thickness of the wall and the floor.
    #[setting(group = "strength", unit = "mm", range = 0.8..=10.0, default = 2.0)]
    pub wall: f64,
    /// Room between what the cup holds and its wall, on each side.
    #[setting(group = "inside", unit = "mm", range = 0.0..=3.0, default = 0.3)]
    pub clearance: f64,
}

impl RoundHolder {
    /// The inside radius, in millimeters.
    pub fn inner_radius(&self) -> f64 {
        self.holds_diameter / 2.0 + self.clearance
    }
}

impl Build for RoundHolder {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        let mut findings = Vec::new();
        if self.height < self.wall + MIN_HOLDER_DEPTH - 1e-9 {
            findings.push(
                Finding::error("round-holder.too_shallow")
                    .with("minimum", self.wall + MIN_HOLDER_DEPTH)
                    .about("height")
                    .about("wall"),
            );
        }
        findings
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let (h, wall) = (self.height, self.wall);
        let inner = self.inner_radius();
        // 1 mm past the rim, so the opening is clean.
        let cup = Solid::cylinder(h, inner + wall)
            .difference(&Solid::cylinder(h - wall + 1.0, inner).translate([0.0, 0.0, wall]))
            .check()?;
        cx.checkpoint()?;
        Ok(Parts::one("holder", cup.to_mesh()))
    }
}
