// SPDX-License-Identifier: MPL-2.0
//! A test-only generator that uses every kind of setting: boxes side by side.
#![allow(dead_code)]

use sampo3d_generators::{
    Build, BuildError, Context, Finding, Generator, Mesh, Parts, Registry, SettingEnum,
};

#[derive(Clone, Copy, Debug, PartialEq, SettingEnum)]
pub enum Corner {
    Square,
    Rounded,
    #[setting(value = "chamfer", title = "Cut Corner")]
    Chamfered,
}

/// Boxes in a row, for the generator framework's tests.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "test-box",
    version = 1,
    core = "1.0",
    title = "Test Box",
    category = "test",
    keywords = ["box", "test"],
    group(id = "size", title = "Size"),
    group(id = "label", title = "Label"),
    group(id = "fit", title = "Fit", advanced),
    output(id = "boxes", title = "{label} Boxes"),
    printing(orientation = "flat", color_changes = "none"),
    preset(id = "cube", title = "Cube", values = r#"{"width": 10, "depth": 10, "height": 10}"#)
)]
pub struct TestBox {
    /// Width of each box.
    #[setting(group = "size", unit = "mm", range = 1.0..=200.0, step = 0.5, default = 20.0, required)]
    pub width: f64,
    /// Depth of each box.
    #[setting(group = "size", unit = "mm", range = 1.0..=200.0, default = 10.0)]
    pub depth: f64,
    /// Height of each box.
    #[setting(group = "size", unit = "mm", range = 0.5..=100.0, default = 5)]
    pub height: f64,
    /// How many boxes, side by side.
    #[setting(group = "size", range = 1..=8, default = 1)]
    pub copies: u32,
    /// The text on the boxes.
    #[setting(group = "label", length = 1..=12, default = "Box")]
    pub label: String,
    #[setting(group = "label", kind = "font", default = "fredoka-bold")]
    pub font: String,
    #[setting(group = "size", default = "square", enum_titles = ["Square", "Round", "Cut"])]
    pub corner: Corner,
    /// Radius of a rounded corner.
    #[setting(group = "size", unit = "mm", range = 0.5..=5.0, default = 1.0, visible_when = "corner == rounded")]
    pub radius: f64,
    #[setting(group = "size", title = "Corner Size", unit = "mm", range = 0.0..=5.0, default = 0.0, visible_when = "corner != square")]
    pub corner_size: f64,
    #[setting(group = "label", default = false)]
    pub engrave: bool,
    #[setting(group = "label", unit = "mm", range = 0.2..=2.0, default = 0.6, visible_when = "engrave")]
    pub engrave_depth: f64,
    /// Gap between parts that fit together.
    #[setting(group = "fit", unit = "mm", range = 0.0..=1.0, default = 0.2, default_from = "printer.fit_clearance", advanced)]
    pub clearance: f64,
    #[setting(group = "fit", unit = "deg", range = -45.0..=45.0, default = -5.0)]
    pub tilt: f64,
    /// Thickness of each wall.
    #[setting(group = "size", unit = "mm", range = 0.4..=2.2, step = 0.1, default = 0.8)]
    pub wall: f32,
    /// Holes in each box's floor.
    #[setting(group = "size", default = 0)]
    pub holes: u8,
}

impl Build for TestBox {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        let mut findings = Vec::new();
        if self.corner == Corner::Rounded && self.radius * 2.0 >= self.width.min(self.depth) {
            findings.push(
                Finding::error("test-box.radius_too_large")
                    .with("maximum", self.width.min(self.depth) / 2.0)
                    .about("radius")
                    .about("width")
                    .about("depth"),
            );
        }
        if self.clearance > 0.5 {
            findings.push(Finding::warning("test-box.loose_fit").about("clearance"));
        }
        findings
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        let (w, d, h) = (self.width as f32, self.depth as f32, self.height as f32);
        let mut mesh = Mesh::default();
        for i in 0..self.copies {
            cx.checkpoint()?;
            let x = i as f32 * (w + 5.0);
            mesh.append(&Mesh::axis_box([x, 0.0, 0.0], [x + w, d, h]));
        }
        Ok(Parts::one("boxes", mesh))
    }
}

pub fn registry() -> Registry {
    let mut registry = Registry::new();
    registry.register::<TestBox>().expect("one test-box");
    registry
}

pub fn manifest() -> serde_json::Value {
    TestBox::manifest()
}
