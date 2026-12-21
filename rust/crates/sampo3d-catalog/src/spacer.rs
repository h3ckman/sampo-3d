// SPDX-License-Identifier: MPL-2.0
//! `spacer`: Spacer.

use sampo3d_generators::{Build, BuildError, Context, Finding, Generator, Parts};
use sampo3d_geometry::Solid;

/// How much smaller than the outside the hole must be, in millimeters: half a millimeter of
/// wall on each side.
pub const MIN_SPACER_WALL: f64 = 1.0;

/// A ring with a hole through it: a washer, standoff or bushing.
///
/// A tube `height` tall, its outside `outer_diameter` and its hole `hole_diameter` across, both
/// 96-gons with a vertex on +X. One part, centered on X = Y = 0, standing on Z = 0.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "spacer",
    version = 1,
    core = "1.0",
    title = "Spacer",
    category = "parts",
    summary = "A ring with a hole through it: a washer, standoff or bushing.",
    keywords = ["spacer", "standoff", "washer", "bushing", "shim", "ring", "sleeve", "collar"],
    group(id = "size", title = "Size"),
    output(id = "spacer", title = "Spacer"),
    printing(orientation = "flat", supports = "none", color_changes = "none")
)]
pub struct Spacer {
    /// The ring's outside diameter.
    #[setting(group = "size", title = "Outside Diameter", unit = "mm", range = 3.0..=300.0, default = 12.0, required)]
    pub outer_diameter: f64,
    /// The hole's diameter: a screw's size plus 0.2 mm for a free fit.
    #[setting(group = "size", unit = "mm", range = 0.5..=290.0, default = 5.2, required)]
    pub hole_diameter: f64,
    /// How tall the ring stands.
    #[setting(group = "size", unit = "mm", range = 0.2..=300.0, default = 10.0, required)]
    pub height: f64,
}

impl Build for Spacer {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        let mut findings = Vec::new();
        if self.hole_diameter > self.outer_diameter - MIN_SPACER_WALL + 1e-9 {
            findings.push(
                Finding::error("spacer.hole_too_wide")
                    .with("maximum", (self.outer_diameter - MIN_SPACER_WALL).max(0.0))
                    .with("smaller_by", MIN_SPACER_WALL)
                    .about("hole_diameter")
                    .about("outer_diameter"),
            );
        }
        findings
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let h = self.height;
        let ring = Solid::cylinder(h, self.outer_diameter / 2.0)
            .difference(
                &Solid::cylinder(h + 2.0, self.hole_diameter / 2.0).translate([0.0, 0.0, -1.0]),
            )
            .check()?;
        cx.checkpoint()?;
        Ok(Parts::one("spacer", ring.to_mesh()))
    }
}
