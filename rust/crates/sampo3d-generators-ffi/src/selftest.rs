// SPDX-License-Identifier: MPL-2.0
//! `core-selftest`: a known part each platform builds through its bindings to check the core
//! end to end (the generators plan's G1 exit check). Buildable by id, never listed.

use sampo3d_generators::{Build, BuildError, Context, Generator, Parts};
use sampo3d_geometry::Solid;

/// The id the self-test is built by.
pub const ID: &str = "core-selftest";

/// A cube with a round hole straight through it, for checking a platform's build of the core.
#[derive(Generator)]
#[generator(
    id = "core-selftest",
    version = 1,
    core = "1.0",
    title = "Core Self-Test",
    category = "test",
    keywords = ["test"],
    group(id = "size", title = "Size"),
    output(id = "body", title = "Body")
)]
pub struct SelfTest {
    /// The length of each edge of the cube; the hole is 10 mm across.
    #[setting(group = "size", unit = "mm", range = 12.0..=100.0, default = 20.0)]
    pub size: f64,
    /// How many times to make the part, checking for cancellation between, so a test can
    /// cancel a build part-way; the result is the same.
    #[setting(group = "size", range = 1..=10000, default = 1)]
    pub repeats: u32,
}

impl Build for SelfTest {
    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        let s = self.size;
        let mut body = Solid::empty();
        for _ in 0..self.repeats.max(1) {
            cx.checkpoint()?;
            let cube = Solid::cube([s, s, s]);
            // A 96-gon, 1 mm past each face so the cut is clean.
            let hole =
                Solid::cylinder_segments(s + 2.0, 5.0, 5.0, 96).translate([s / 2.0, s / 2.0, -1.0]);
            body = cube.difference(&hole).check()?;
        }
        cx.checkpoint()?;
        Ok(Parts::one("body", body.to_mesh()))
    }
}
