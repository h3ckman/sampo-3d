// SPDX-License-Identifier: MPL-2.0
//! `box-with-lid`: Box with Lid.

use sampo3d_generators::{Build, BuildError, Context, Finding, Generator, Parts};
use sampo3d_geometry::Solid;

/// The thickness of the lid's lip, in millimeters.
pub const LIP_THICKNESS: f64 = 1.2;
/// The tallest the lid's lip gets, in millimeters; a shallow box gets half its inside height.
pub const MAX_LIP_HEIGHT: f64 = 5.0;
/// The space between the box and the lid on the plate, in millimeters.
pub const LID_GAP: f64 = 10.0;

/// An open box sized by its inside, and a lid with a lip that sits inside the box's walls.
///
/// The box is the inside plus `wall` on every side and under the floor. The lid is a plate as
/// big as the box's outside and `wall` thick, with a lip [`LIP_THICKNESS`] thick around the
/// inside less `clearance` on each side, `min(5, inner_height / 2)` tall; it prints upside
/// down, the plate on the bed. Two parts side by side on X, [`LID_GAP`] apart, the box to the
/// left: together centered on X = Y = 0, standing on Z = 0.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "box-with-lid",
    version = 1,
    core = "1.0",
    title = "Box with Lid",
    category = "storage",
    summary = "An open box sized by its inside, and a lid with a lip, side by side on the plate.",
    keywords = ["box", "case", "container", "bin", "tray", "lid", "storage", "organizer"],
    group(id = "inside", title = "Inside"),
    group(id = "strength", title = "Strength"),
    output(id = "box", title = "Box"),
    output(id = "lid", title = "Lid"),
    printing(orientation = "as-built", supports = "none", color_changes = "none")
)]
pub struct BoxWithLid {
    /// The inside's width, left to right.
    #[setting(group = "inside", title = "Inside Width", unit = "mm", range = 3.0..=300.0, default = 60.0, required)]
    pub inner_width: f64,
    /// The inside's depth, front to back.
    #[setting(group = "inside", title = "Inside Depth", unit = "mm", range = 3.0..=300.0, default = 40.0, required)]
    pub inner_depth: f64,
    /// The inside's height, floor to rim.
    #[setting(group = "inside", title = "Inside Height", unit = "mm", range = 2.0..=300.0, default = 25.0, required)]
    pub inner_height: f64,
    /// The thickness of the walls, the floor and the lid's plate.
    #[setting(group = "strength", unit = "mm", range = 0.8..=10.0, default = 2.0)]
    pub wall: f64,
    /// Room between the lid's lip and the box's walls, on each side, so the lid fits without force.
    #[setting(group = "strength", unit = "mm", range = 0.0..=2.0, default = 0.3)]
    pub clearance: f64,
}

impl BoxWithLid {
    /// The box's outside: width, depth and height.
    pub fn outside(&self) -> [f64; 3] {
        [
            self.inner_width + 2.0 * self.wall,
            self.inner_depth + 2.0 * self.wall,
            self.inner_height + self.wall,
        ]
    }

    /// The outside of the lid's lip: width and depth.
    pub fn lip(&self) -> [f64; 2] {
        [
            self.inner_width - 2.0 * self.clearance,
            self.inner_depth - 2.0 * self.clearance,
        ]
    }

    /// The height of the lid's lip above its plate.
    pub fn lip_height(&self) -> f64 {
        MAX_LIP_HEIGHT.min(self.inner_height / 2.0)
    }
}

/// A box of `size` centered on X = Y = 0, standing on Z = `z`.
fn block(size: [f64; 3], z: f64) -> Solid {
    Solid::cube_centered(size).translate([0.0, 0.0, z + size[2] / 2.0])
}

impl Build for BoxWithLid {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        let mut findings = Vec::new();
        let [lw, ld] = self.lip();
        if lw.min(ld) <= 2.0 * LIP_THICKNESS + 1e-9 {
            findings.push(
                Finding::error("box-with-lid.no_room_for_lip")
                    .with("minimum", 2.0 * LIP_THICKNESS + 2.0 * self.clearance)
                    .with("lip", LIP_THICKNESS)
                    .about("inner_width")
                    .about("inner_depth")
                    .about("clearance"),
            );
        }
        findings
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let [ow, od, oh] = self.outside();
        let wall = self.wall;
        // The inside, 1 mm past the rim so the opening is clean.
        let open = block(
            [self.inner_width, self.inner_depth, self.inner_height + 1.0],
            wall,
        );
        let tray = block([ow, od, oh], 0.0).difference(&open).check()?;
        cx.checkpoint()?;
        let [lw, ld] = self.lip();
        let lh = self.lip_height();
        // The lip reaches down through the plate, so the two overlap rather than meet at a
        // face whose height rounds differently in each.
        let ring = block([lw, ld, wall + lh], 0.0).difference(&block(
            [
                lw - 2.0 * LIP_THICKNESS,
                ld - 2.0 * LIP_THICKNESS,
                wall + lh + 2.0,
            ],
            -1.0,
        ));
        let lid = block([ow, od, wall], 0.0).union(&ring).check()?;
        cx.checkpoint()?;
        let x = (ow + LID_GAP) / 2.0;
        Ok(Parts::one("box", tray.translate([-x, 0.0, 0.0]).to_mesh())
            .with("lid", lid.translate([x, 0.0, 0.0]).to_mesh()))
    }
}
