// SPDX-License-Identifier: MPL-2.0
//! `basic-shape`: Basic Shape.

use sampo3d_generators::{Build, BuildError, Context, Finding, Generator, Parts, SettingEnum};
use sampo3d_geometry::{DEFAULT_SEGMENTS, Solid};

/// Which shape to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingEnum)]
pub enum ShapeKind {
    /// A box: width, depth and height.
    Box,
    /// A cylinder: diameter and height.
    Cylinder,
    /// A tube: outside and hole diameters, and height.
    Tube,
    /// A hexagonal prism: across flats, and height.
    #[setting(title = "Hex Prism")]
    HexPrism,
    /// A cone or a frustum: bottom and top diameters, and height.
    Cone,
    /// A square pyramid: base, and height.
    Pyramid,
}

/// How much smaller than a tube's outside its hole must be, in millimeters.
pub const MIN_TUBE_WALL: f64 = 1.2;

/// A simple solid: box, cylinder, tube, hexagonal prism, cone or pyramid.
///
/// Every shape stands on Z = 0, centered on X = Y = 0, `height` tall. Round shapes are 96-gons
/// with a vertex on +X; the hexagon has a vertex on +X (its flats face ±Y); the box's and the
/// pyramid's sides face the axes. A cone with a `top_diameter` of 0 comes to a point.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "basic-shape",
    version = 1,
    core = "1.0",
    title = "Basic Shape",
    category = "shapes",
    summary = "A simple solid: a box, cylinder, tube, hexagonal prism, cone or pyramid.",
    keywords = ["shape", "box", "cube", "cylinder", "tube", "hexagon", "prism", "cone", "pyramid", "calibration"],
    group(id = "shape", title = "Shape"),
    group(id = "size", title = "Size"),
    output(id = "shape", title = "Shape"),
    printing(orientation = "flat", supports = "none", color_changes = "none")
)]
pub struct BasicShape {
    /// Which shape to make.
    #[setting(group = "shape", default = "box", required)]
    pub shape: ShapeKind,
    /// The box's width, left to right.
    #[setting(group = "size", unit = "mm", range = 5.0..=250.0, default = 20.0, visible_when = "shape == box")]
    pub width: f64,
    /// The box's depth, front to back.
    #[setting(group = "size", unit = "mm", range = 5.0..=250.0, default = 20.0, visible_when = "shape == box")]
    pub depth: f64,
    /// The cylinder's diameter.
    #[setting(group = "size", unit = "mm", range = 2.0..=200.0, default = 20.0, visible_when = "shape == cylinder")]
    pub diameter: f64,
    /// The tube's outside diameter.
    #[setting(group = "size", title = "Outside Diameter", unit = "mm", range = 3.0..=150.0, default = 12.0, visible_when = "shape == tube")]
    pub outer_diameter: f64,
    /// The tube's hole: a screw's size plus 0.2 mm for a free fit.
    #[setting(group = "size", title = "Hole Diameter", unit = "mm", range = 1.0..=140.0, default = 5.2, visible_when = "shape == tube")]
    pub inner_diameter: f64,
    /// The hexagon's width between opposite flat sides.
    #[setting(group = "size", unit = "mm", range = 3.0..=150.0, default = 10.0, visible_when = "shape == hex_prism")]
    pub across_flats: f64,
    /// The cone's diameter at the bottom.
    #[setting(group = "size", unit = "mm", range = 2.0..=200.0, default = 30.0, visible_when = "shape == cone")]
    pub bottom_diameter: f64,
    /// The cone's diameter at the top: 0 for a point.
    #[setting(group = "size", unit = "mm", range = 0.0..=200.0, default = 0.0, visible_when = "shape == cone")]
    pub top_diameter: f64,
    /// The pyramid's square base, along each side.
    #[setting(group = "size", unit = "mm", range = 2.0..=200.0, default = 30.0, visible_when = "shape == pyramid")]
    pub base: f64,
    /// How tall the shape stands.
    #[setting(group = "size", unit = "mm", range = 0.1..=200.0, default = 20.0, required)]
    pub height: f64,
}

impl Build for BasicShape {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        let mut findings = Vec::new();
        if self.shape == ShapeKind::Tube
            && self.inner_diameter > self.outer_diameter - MIN_TUBE_WALL + 1e-9
        {
            findings.push(
                Finding::error("basic-shape.hole_too_wide")
                    .with("maximum", (self.outer_diameter - MIN_TUBE_WALL).max(0.0))
                    .with("smaller_by", MIN_TUBE_WALL)
                    .about("inner_diameter")
                    .about("outer_diameter"),
            );
        }
        findings
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let h = self.height;
        let solid = match self.shape {
            ShapeKind::Box => {
                Solid::cube_centered([self.width, self.depth, h]).translate([0.0, 0.0, h / 2.0])
            }
            ShapeKind::Cylinder => Solid::cylinder(h, self.diameter / 2.0),
            ShapeKind::Tube => Solid::cylinder(h, self.outer_diameter / 2.0).difference(
                &Solid::cylinder(h + 2.0, self.inner_diameter / 2.0).translate([0.0, 0.0, -1.0]),
            ),
            ShapeKind::HexPrism => {
                let r = self.across_flats / 3f64.sqrt();
                Solid::cylinder_segments(h, r, r, 6)
            }
            ShapeKind::Cone => Solid::cylinder_segments(
                h,
                self.bottom_diameter / 2.0,
                self.top_diameter / 2.0,
                DEFAULT_SEGMENTS,
            ),
            ShapeKind::Pyramid => Solid::cylinder_segments(h, self.base / 2f64.sqrt(), 0.0, 4)
                .rotate([0.0, 0.0, 45.0]),
        }
        .check()?;
        cx.checkpoint()?;
        Ok(Parts::one("shape", solid.to_mesh()))
    }
}
