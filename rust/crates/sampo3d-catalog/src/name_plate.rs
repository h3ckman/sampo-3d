// SPDX-License-Identifier: MPL-2.0
//! `name-plate`: Name Plate.

use sampo3d_generators::{
    Build, BuildError, Context, Finding, Generator, Parts, Preview, PreviewPart, SettingEnum,
};
use sampo3d_geometry::{Shape, Solid};
use sampo3d_text::TextOutline;

use crate::text::{glyph_meshes, lay_out, plate_outline, text_findings};

/// The plate's outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingEnum)]
pub enum PlateShape {
    /// A rectangle with square corners.
    Rectangle,
    /// A rectangle with rounded corners.
    #[setting(title = "Rounded Rectangle")]
    Rounded,
    /// A rectangle with half-circle ends.
    Pill,
    /// An ellipse.
    Oval,
    /// The letters' own outline, grown by the border.
    #[setting(title = "Follow the Letters")]
    FollowLetters,
}

/// Whether the letters stand on the plate or are cut into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingEnum)]
pub enum TextStyle {
    /// The letters stand on the plate.
    Raised,
    /// The letters are cut into the plate.
    #[setting(title = "Cut In")]
    CutIn,
}

/// The least plate left under cut-in letters, in millimeters.
pub const MIN_FLOOR: f64 = 1.2;

/// Text on a shaped plate, raised or cut in.
///
/// The plate leaves `margin` all round the letters' ink: a rectangle; a rounded rectangle with
/// corners of `margin`; a pill whose round ends clear the text by `margin`; the smallest oval
/// through the margin box's corners (√2 times its half sizes); or the letters grown by `margin`,
/// holes filled and pieces bridged into one. One part, centered on X = Y = 0, standing on Z = 0.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "name-plate",
    version = 1,
    core = "1.0",
    title = "Name Plate",
    category = "text",
    summary = "A name or short text on a shaped plate, raised or cut in.",
    keywords = ["name", "plate", "sign", "door", "desk", "label"],
    group(id = "text", title = "Text"),
    group(id = "plate", title = "Plate"),
    output(id = "plate", title = "{text} Name Plate"),
    printing(orientation = "flat", color_changes = "none")
)]
pub struct NamePlate {
    /// The words on the plate.
    #[setting(group = "text", length = 1..=40, default = "Thingforge", required)]
    pub text: String,
    /// The font the letters are set in.
    #[setting(group = "text", kind = "font", default = "fredoka-bold", required)]
    pub font: String,
    /// Height of a capital letter.
    #[setting(group = "text", unit = "mm", range = 6.0..=60.0, step = 0.5, default = 20.0, required)]
    pub letter_height: f64,
    /// Whether the letters stand on the plate or are cut into it.
    #[setting(group = "text", default = "raised")]
    pub text_style: TextStyle,
    /// How far the letters stand up, or how deep they're cut.
    #[setting(group = "text", unit = "mm", range = 0.6..=5.0, default = 1.0)]
    pub depth: f64,
    /// The plate's outline.
    #[setting(group = "plate", default = "rounded")]
    pub shape: PlateShape,
    /// Space between the letters and the plate's edge.
    #[setting(group = "plate", unit = "mm", range = 1.0..=30.0, default = 5.0)]
    pub margin: f64,
    /// Thickness of the plate.
    #[setting(group = "plate", unit = "mm", range = 1.5..=10.0, default = 3.0)]
    pub thickness: f64,
}

impl NamePlate {
    /// The plate and the letters in 2D, both centered on the letters' ink; and the laid-out text
    /// with the offset that centers it, for a preview's glyphs.
    fn outlines(&self) -> Result<(Shape, Shape, TextOutline, [f64; 2]), BuildError> {
        let laid = lay_out(&self.text, &self.font, self.letter_height)?;
        let ink = laid.shape.bounds().ok_or_else(|| BuildError::Failed {
            finding: Finding::error("text.empty").about("text"),
        })?;
        let centre = [
            -(ink.min[0] + ink.max[0]) / 2.0,
            -(ink.min[1] + ink.max[1]) / 2.0,
        ];
        let letters = laid.shape.translate(centre).check()?;
        let [tw, th] = ink.size();
        let m = self.margin;
        let (w, h) = (tw + 2.0 * m, th + 2.0 * m);
        let plate = match self.shape {
            PlateShape::Rectangle => Shape::rectangle_centered([w, h]),
            PlateShape::Rounded => {
                Shape::rounded_rectangle([w, h], m).translate([-w / 2.0, -h / 2.0])
            }
            PlateShape::Pill => {
                let length = tw + h;
                Shape::rounded_rectangle([length, h], h / 2.0).translate([-length / 2.0, -h / 2.0])
            }
            PlateShape::Oval => {
                let k = std::f64::consts::SQRT_2 / 2.0;
                Shape::circle(1.0).scale([w * k, h * k])
            }
            PlateShape::FollowLetters => {
                plate_outline(&letters, m, (0.4 * self.letter_height).max(2.0))
            }
        };
        Ok((plate.check()?, letters, laid.outline, centre))
    }
}

impl Build for NamePlate {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        let mut findings = Vec::new();
        if self.text_style == TextStyle::CutIn && self.depth > self.thickness - MIN_FLOOR + 1e-9 {
            findings.push(
                Finding::error("name-plate.cut_too_deep")
                    .with("maximum", (self.thickness - MIN_FLOOR).max(0.0))
                    .with("floor", MIN_FLOOR)
                    .about("depth")
                    .about("thickness")
                    .about("text_style"),
            );
        }
        findings.extend(text_findings(&self.text, &self.font, self.letter_height));
        findings
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let (plate, letters, ..) = self.outlines()?;
        cx.checkpoint()?;
        let base = plate.extrude(self.thickness);
        let body: Solid = match self.text_style {
            TextStyle::Raised => {
                base.union(
                    &letters
                        .extrude(self.depth)
                        .translate([0.0, 0.0, self.thickness]),
                )
            }
            // 1 mm past the top, so the cut is clean.
            TextStyle::CutIn => base.difference(&letters.extrude(self.depth + 1.0).translate([
                0.0,
                0.0,
                self.thickness - self.depth,
            ])),
        }
        .check()?;
        cx.checkpoint()?;
        Ok(Parts::one("plate", body.to_mesh()))
    }

    /// The build's plate and letters as separate shells, without a 3D boolean: raised letters
    /// each stand on the plate; cut-in letters are two stacked layers, the whole plate up to the
    /// floor and the plate less the letters (a 2D difference) above it, the same region the
    /// build cuts. Its bounds are the build's, since the plate holds every letter.
    fn preview(&self, cx: &Context) -> Result<Preview, BuildError> {
        cx.checkpoint()?;
        let (plate, letters, text, centre) = self.outlines()?;
        cx.checkpoint()?;
        let pieces = match self.text_style {
            TextStyle::Raised => {
                let mut pieces = vec![plate.extrude(self.thickness).check()?.to_mesh()];
                pieces.extend(glyph_meshes(&text, centre, self.depth, self.thickness)?);
                pieces
            }
            TextStyle::CutIn => {
                let floor = self.thickness - self.depth;
                let top = plate.difference(&letters).check()?;
                vec![
                    plate.extrude(floor).check()?.to_mesh(),
                    top.extrude(self.depth)
                        .translate([0.0, 0.0, floor])
                        .check()?
                        .to_mesh(),
                ]
            }
        };
        cx.checkpoint()?;
        Ok(Preview::Separate(vec![PreviewPart::new("plate", &pieces)]))
    }
}
