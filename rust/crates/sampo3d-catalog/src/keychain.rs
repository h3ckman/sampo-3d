// SPDX-License-Identifier: MPL-2.0
//! `text-keychain`: Name Keychain.

use sampo3d_generators::{
    Build, BuildError, Context, Finding, Generator, Parts, Preview, PreviewPart, SettingEnum,
};
use sampo3d_geometry::{Shape, Solid};
use sampo3d_text::TextOutline;

use crate::text::{glyph_meshes, lay_out, plate_outline, text_findings};

/// Which end of the keychain the ring hole is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, SettingEnum)]
pub enum RingSide {
    /// The ring hole is left of the letters.
    Left,
    /// The ring hole is right of the letters.
    Right,
    /// No ring hole.
    #[setting(title = "No Ring Hole")]
    None,
}

/// A name on a plate that follows the letters, with a ring hole.
///
/// The plate is the letters grown by `border` with round corners, holes filled and pieces
/// bridged into one; a ring tab (a circle of `hole` plus a wall of `max(border, 2)` all round)
/// joins it at one end by a hull, and the hole goes through. The letters stand `raised` on top.
/// One part, centered on X = Y = 0, standing on Z = 0.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "text-keychain",
    version = 1,
    core = "1.0",
    title = "Name Keychain",
    category = "text",
    summary = "A name on a plate that follows the letters, with a ring hole.",
    keywords = ["keychain", "name", "tag", "gift"],
    group(id = "text", title = "Text"),
    group(id = "plate", title = "Plate"),
    group(id = "ring", title = "Ring Hole"),
    output(id = "keychain", title = "{text} Keychain"),
    printing(orientation = "flat", color_changes = "none"),
    preset(id = "classic", title = "Classic", values = r#"{"font": "fredoka-bold"}"#)
)]
pub struct Keychain {
    /// The word or name on the keychain.
    #[setting(group = "text", length = 1..=24, default = "Thingforge", required)]
    pub text: String,
    /// The font the letters are set in.
    #[setting(group = "text", kind = "font", default = "fredoka-bold", required)]
    pub font: String,
    /// Height of a capital letter.
    #[setting(group = "text", unit = "mm", range = 6.0..=40.0, step = 0.5, default = 14.0, required)]
    pub letter_height: f64,
    /// Thickness of the plate under the letters.
    #[setting(group = "plate", unit = "mm", range = 1.2..=10.0, default = 2.4)]
    pub plate_thickness: f64,
    /// How far the letters stand above the plate.
    #[setting(group = "plate", title = "Raised Height", unit = "mm", range = 0.6..=5.0, default = 1.2)]
    pub raised: f64,
    /// How far the plate reaches past the letters.
    #[setting(group = "plate", unit = "mm", range = 1.0..=10.0, default = 2.5)]
    pub border: f64,
    /// Which end the ring hole is on.
    #[setting(group = "ring", title = "Ring Hole", default = "left")]
    pub ring_side: RingSide,
    /// Diameter of the ring hole.
    #[setting(group = "ring", title = "Hole Diameter", unit = "mm", range = 2.5..=8.0, default = 4.0, visible_when = "ring_side != none")]
    pub hole: f64,
}

impl Keychain {
    /// The wall around the ring hole, in millimeters.
    pub fn ring_wall(&self) -> f64 {
        self.border.max(2.0)
    }

    /// The plate and the letters in 2D, centered, and the ring hole's center when there is one.
    fn outlines(&self) -> Result<Outlines, BuildError> {
        let laid = lay_out(&self.text, &self.font, self.letter_height)?;
        let letters = laid.shape.check()?;
        let bridge = (0.4 * self.letter_height).max(2.0);
        let mut plate = plate_outline(&letters, self.border, bridge).check()?;
        let mut hole_centre = None;
        if self.ring_side != RingSide::None {
            let bounds = plate.bounds().ok_or_else(empty)?;
            let r_hole = self.hole / 2.0;
            let r_ring = r_hole + self.ring_wall();
            // The hole sits just past the plate's end, so it never cuts a letter; the ring's
            // inner wall overlaps the plate, and a hull with the plate's end makes the tab.
            let (x, strip_x) = match self.ring_side {
                RingSide::Left => (bounds.min[0] - r_hole, bounds.min[0]),
                _ => (bounds.max[0] + r_hole, bounds.max[0] - 2.0 * r_ring),
            };
            let y = self.letter_height / 2.0;
            let height = bounds.max[1] - bounds.min[1];
            let strip = Shape::rectangle([2.0 * r_ring, height + 2.0])
                .translate([strip_x, bounds.min[1] - 1.0]);
            let end = plate.intersection(&strip);
            let ring = Shape::circle(r_ring).translate([x, y]);
            let tab = Shape::hull_all(&[ring, end]);
            plate = plate
                .union(&tab)
                .difference(&Shape::circle(r_hole).translate([x, y]))
                .check()?;
            hole_centre = Some([x, y]);
        }
        let bounds = plate.bounds().ok_or_else(empty)?;
        let centre = [
            -(bounds.min[0] + bounds.max[0]) / 2.0,
            -(bounds.min[1] + bounds.max[1]) / 2.0,
        ];
        Ok(Outlines {
            plate: plate.translate(centre),
            letters: letters.translate(centre),
            hole_centre: hole_centre.map(|h| [h[0] + centre[0], h[1] + centre[1]]),
            text: laid.outline,
            centre,
        })
    }

    /// Where the ring hole's center lands in the built part, if it has one.
    pub fn hole_centre(&self) -> Result<Option<[f64; 2]>, BuildError> {
        Ok(self.outlines()?.hole_centre)
    }
}

/// A keychain in 2D, centered: what its build and its preview both extrude.
struct Outlines {
    plate: Shape,
    letters: Shape,
    hole_centre: Option<[f64; 2]>,
    /// The laid-out text, each glyph on its own, before centering by `centre`.
    text: TextOutline,
    centre: [f64; 2],
}

fn empty() -> BuildError {
    BuildError::Failed {
        finding: Finding::error("text.empty").about("text"),
    }
}

impl Build for Keychain {
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        text_findings(&self.text, &self.font, self.letter_height)
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let Outlines { plate, letters, .. } = self.outlines()?;
        cx.checkpoint()?;
        let base = plate.extrude(self.plate_thickness);
        let raised = letters
            .extrude(self.raised)
            .translate([0.0, 0.0, self.plate_thickness]);
        let body: Solid = base.union(&raised).check()?;
        cx.checkpoint()?;
        Ok(Parts::one("keychain", body.to_mesh()))
    }

    /// The build's plate (with its ring tab and hole) and each letter standing on it, as
    /// separate shells: no 3D union. Its bounds are the build's, since the plate holds every
    /// letter and the heights are the same.
    fn preview(&self, cx: &Context) -> Result<Preview, BuildError> {
        cx.checkpoint()?;
        let outlines = self.outlines()?;
        cx.checkpoint()?;
        let base = outlines
            .plate
            .extrude(self.plate_thickness)
            .check()?
            .to_mesh();
        let letters = glyph_meshes(
            &outlines.text,
            outlines.centre,
            self.raised,
            self.plate_thickness,
        )?;
        cx.checkpoint()?;
        Ok(Preview::Separate(vec![PreviewPart::new(
            "keychain",
            std::iter::once(&base).chain(&letters),
        )]))
    }
}
