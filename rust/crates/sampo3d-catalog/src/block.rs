// SPDX-License-Identifier: MPL-2.0
//! `block`: Block.

use sampo3d_generators::{Build, BuildError, Context, Finding, Generator, Parts};
use sampo3d_geometry::Solid;

/// A solid block the size you measured, to check a fit or replace a simple part.
///
/// One box, `width` along X, `depth` along Y and `height` along Z, centered on X = Y = 0 and
/// standing on Z = 0.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "block",
    version = 1,
    core = "1.0",
    title = "Block",
    category = "parts",
    summary = "A solid block the size you measured, to check a fit or replace a simple part.",
    keywords = ["block", "replacement", "cube", "brick", "plug", "foot", "spacer"],
    group(id = "size", title = "Size"),
    output(id = "block", title = "Block"),
    printing(orientation = "flat", supports = "none", color_changes = "none")
)]
pub struct Block {
    /// The width, left to right.
    #[setting(group = "size", unit = "mm", range = 0.2..=300.0, default = 20.0, required)]
    pub width: f64,
    /// The depth, front to back.
    #[setting(group = "size", unit = "mm", range = 0.2..=300.0, default = 20.0, required)]
    pub depth: f64,
    /// The height.
    #[setting(group = "size", unit = "mm", range = 0.2..=300.0, default = 20.0, required)]
    pub height: f64,
}

impl Build for Block {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        Vec::new()
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let size = [self.width, self.depth, self.height];
        let block = Solid::cube_centered(size)
            .translate([0.0, 0.0, self.height / 2.0])
            .check()?;
        Ok(Parts::one("block", block.to_mesh()))
    }
}
