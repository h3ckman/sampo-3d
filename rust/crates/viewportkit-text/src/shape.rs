// SPDX-License-Identifier: MPL-2.0
//! Laid-out text as a [`Shape`], and the thin-stroke test.

use viewportkit_geometry::{Join, Rect, Shape};

use crate::{TextError, TextOutline};

/// Gaps narrower than this are closed by [`TextOutline::to_shape`], in millimeters: script
/// letters that nearly touch become one piece.
pub const WELD_GAP_MM: f64 = 0.2;

impl TextOutline {
    /// Each glyph as its own shape (its contours under the non-zero rule), in glyph order. A
    /// space gives an empty shape.
    pub fn glyph_shapes(&self) -> Vec<Shape> {
        self.glyphs
            .iter()
            .map(|g| Shape::polygons(&g.contours))
            .collect()
    }

    /// The text as one region: every glyph's contours filled with the non-zero rule, the glyphs
    /// unioned, then welded so gaps under [`WELD_GAP_MM`] close.
    pub fn to_shape(&self) -> Shape {
        self.to_shape_welded(WELD_GAP_MM)
    }

    /// [`TextOutline::to_shape`] closing gaps under `gap` millimeters (grown by half of it, then
    /// shrunk back); 0 doesn't weld. A gap that isn't finite and at least 0 makes a failed shape.
    pub fn to_shape_welded(&self, gap: f64) -> Shape {
        let union = Shape::union_all(&self.glyph_shapes());
        weld(&union, gap)
    }
}

/// Closes gaps under `gap` millimeters: grows the region by half of it with round corners, then
/// shrinks it back.
pub fn weld(shape: &Shape, gap: f64) -> Shape {
    if gap == 0.0 {
        return shape.clone();
    }
    if !(gap.is_finite() && gap > 0.0) {
        return shape.offset(f64::NAN, Join::Round);
    }
    shape
        .offset(gap / 2.0, Join::Round)
        .offset(-gap / 2.0, Join::Round)
}

/// A part of the text too thin to print.
#[derive(Clone, Debug, PartialEq)]
pub struct ThinPart {
    /// The box around it, in millimeters.
    pub bounds: Rect,
    /// Its area in square millimeters.
    pub area: f64,
    /// The clusters (character indices, as in [`crate::GlyphOutline::cluster`]) of the glyphs it
    /// lies in, ascending.
    pub clusters: Vec<usize>,
    /// A whole piece that vanishes, rather than a thin stretch of a bigger piece.
    pub whole_piece: bool,
}

/// The least area, as a multiple of the minimum stroke squared, a thinned-away region must have
/// to count. A square corner loses about 0.05 of it to the test, so corners never count.
const THIN_AREA_FACTOR: f64 = 0.25;

/// Plan §5's test: insets `shape` by half of `min_stroke` (millimeters) and grows it back. A
/// piece that vanishes is too thin, and so is any stretch the round trip loses whose area is at
/// least a quarter of `min_stroke` squared. `outline` is the text `shape` was made from (welded
/// or thickened); each part names the glyph clusters it lies in.
///
/// Errors: a `min_stroke` that isn't finite and positive.
pub fn thin_strokes(
    shape: &Shape,
    outline: &TextOutline,
    min_stroke: f64,
) -> Result<Vec<ThinPart>, TextError> {
    if !(min_stroke.is_finite() && min_stroke > 0.0) {
        return Err(TextError::InvalidOption { what: "min_stroke" });
    }
    let r = min_stroke / 2.0;
    let min_area = THIN_AREA_FACTOR * min_stroke * min_stroke;
    let glyph_shapes = outline.glyph_shapes();
    let mut parts = Vec::new();
    for piece in shape.decompose() {
        let inset = piece.offset(-r, Join::Round);
        if inset.is_empty() {
            if let Some(part) = thin_part(&piece, true, outline, &glyph_shapes) {
                parts.push(part);
            }
            continue;
        }
        let opened = inset.offset(r, Join::Round);
        let lost = piece.difference(&opened);
        for region in lost.decompose() {
            if region.area() < min_area {
                continue;
            }
            if let Some(part) = thin_part(&region, false, outline, &glyph_shapes) {
                parts.push(part);
            }
        }
    }
    Ok(parts)
}

fn thin_part(
    region: &Shape,
    whole_piece: bool,
    outline: &TextOutline,
    glyph_shapes: &[Shape],
) -> Option<ThinPart> {
    let bounds = region.bounds()?;
    let mut clusters: Vec<usize> = outline
        .glyphs
        .iter()
        .zip(glyph_shapes)
        .filter(|(g, s)| {
            g.bounds.is_some_and(|b| overlaps(&b, &bounds)) && !s.intersection(region).is_empty()
        })
        .map(|(g, _)| g.cluster)
        .collect();
    clusters.sort_unstable();
    clusters.dedup();
    Some(ThinPart {
        bounds,
        area: region.area(),
        clusters,
        whole_piece,
    })
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.min[0] <= b.max[0] && b.min[0] <= a.max[0] && a.min[1] <= b.max[1] && b.min[1] <= a.max[1]
}
