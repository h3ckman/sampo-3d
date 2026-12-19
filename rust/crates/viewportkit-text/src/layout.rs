// SPDX-License-Identifier: MPL-2.0
//! Shaping text and turning its glyphs into flattened contours in millimeters.

use std::ops::Range;

use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder, Tag};
use rustybuzz::{Feature, UnicodeBuffer};
use viewportkit_geometry::Rect;

use crate::{FontTable, TextError};

/// The furthest a flattened curve strays from the true curve, in millimeters.
pub const CHORD_ERROR_MM: f64 = 0.02;

/// The most segments one curve is cut into, whatever its size.
const MAX_SEGMENTS_PER_CURVE: usize = 4096;

/// The largest cap height a layout takes, in millimeters.
pub const MAX_CAP_HEIGHT_MM: f64 = 10_000.0;

/// The smallest cap height a layout takes, in millimeters: below it no printer draws a letter,
/// and the flattening tolerance would be most of a glyph.
pub const MIN_CAP_HEIGHT_MM: f64 = 0.5;

/// Where each line sits against X = 0, measured by its advance (not its ink).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    /// Lines start at X = 0.
    #[default]
    Left,
    /// Lines are centered on X = 0.
    Center,
    /// Lines end at X = 0.
    Right,
}

/// The direction text runs in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Direction {
    /// From the text's script: right to left for Arabic or Hebrew, left to right otherwise.
    #[default]
    Auto,
    /// Left to right.
    LeftToRight,
    /// Right to left.
    RightToLeft,
}

/// How [`FontTable::layout`] sets text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutOptions {
    /// The height of a capital letter above the baseline, in millimeters: the top of the font's
    /// 'H' (or its OS/2 cap height where it has no 'H').
    pub cap_height: f64,
    /// How lines line up with each other.
    pub align: Align,
    /// Baseline to baseline, as a multiple of the font's own line height (ascender − descender
    /// + line gap); 1 is the font's spacing.
    pub line_spacing: f64,
    /// Millimeters added between letters (after each cluster but the line's last); negative
    /// tightens.
    pub letter_spacing: f64,
    /// The font's kerning (its `kern` feature); off sets letters by their advances alone.
    pub kerning: bool,
    /// Which way the text runs.
    pub direction: Direction,
}

impl Default for LayoutOptions {
    fn default() -> LayoutOptions {
        LayoutOptions {
            cap_height: 14.0,
            align: Align::Left,
            line_spacing: 1.0,
            letter_spacing: 0.0,
            kerning: true,
            direction: Direction::Auto,
        }
    }
}

/// One shaped glyph, placed.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphOutline {
    /// The index, in characters (Unicode scalar values) of the whole text, of the first
    /// character this glyph draws. A ligature draws several; a letter with marks may take several
    /// glyphs with the same cluster.
    pub cluster: usize,
    /// The line it's on, from 0 at the top.
    pub line: usize,
    /// The glyph in the font.
    pub glyph_id: u16,
    /// The pen position it's drawn from, on its line's baseline, in millimeters.
    pub origin: [f64; 2],
    /// How far the pen moves after it, in millimeters (letter spacing not included).
    pub advance: f64,
    /// Closed contours in millimeters, the last point not repeating the first, filled with the
    /// non-zero rule. Empty for a space.
    pub contours: Vec<Vec<[f64; 2]>>,
    /// The box around its contours; `None` for a glyph with none.
    pub bounds: Option<Rect>,
}

/// One line of laid-out text.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The baseline's Y in millimeters: 0 for the first line, below it for the next.
    pub baseline: f64,
    /// Where the line's advance starts, in millimeters (0 for left-aligned text).
    pub left: f64,
    /// The line's advance width in millimeters, letter spacing included.
    pub advance: f64,
    /// The characters of the text it holds (indices in characters).
    pub characters: Range<usize>,
    /// Its glyphs in [`TextOutline::glyphs`].
    pub glyphs: Range<usize>,
}

/// Text laid out as glyph contours in millimeters: X to the right, Y up, the first line's
/// baseline at Y = 0.
#[derive(Clone, Debug, PartialEq)]
pub struct TextOutline {
    /// The font it was set in.
    pub font_id: String,
    /// The cap height it was set at, in millimeters.
    pub cap_height: f64,
    /// Millimeters per font unit.
    pub scale: f64,
    /// Every glyph in visual order, line by line.
    pub glyphs: Vec<GlyphOutline>,
    /// Each line, top to bottom.
    pub lines: Vec<Line>,
}

impl TextOutline {
    /// Every glyph's contours together.
    pub fn contours(&self) -> Vec<Vec<[f64; 2]>> {
        self.glyphs
            .iter()
            .flat_map(|g| g.contours.iter().cloned())
            .collect()
    }

    /// The box around every glyph's contours; `None` when nothing is drawn.
    pub fn bounds(&self) -> Option<Rect> {
        self.glyphs
            .iter()
            .filter_map(|g| g.bounds)
            .reduce(|a, b| Rect {
                min: [a.min[0].min(b.min[0]), a.min[1].min(b.min[1])],
                max: [a.max[0].max(b.max[0]), a.max[1].max(b.max[1])],
            })
    }

    /// The widest line's advance, in millimeters.
    pub fn advance(&self) -> f64 {
        self.lines.iter().map(|l| l.advance).fold(0.0, f64::max)
    }
}

impl FontTable {
    /// Shapes `text` in the font `font_id` and returns its glyphs as contours in millimeters.
    ///
    /// Each line (split at `\n`) is shaped on its own, with kerning, ligatures and the font's
    /// joining forms, in the direction the options give. Curves are flattened to
    /// [`CHORD_ERROR_MM`].
    ///
    /// Errors: an unknown font; text with nothing to draw (only spaces, line breaks, controls and
    /// invisible characters such as U+200B); a cap height that isn't finite or lies outside
    /// [`MIN_CAP_HEIGHT_MM`]...[`MAX_CAP_HEIGHT_MM`]; a line spacing that isn't finite and at
    /// least 0; a letter spacing that isn't finite; characters the font has no glyph for after
    /// shaping (so "e" + U+0301 is fine in a font with "é"), listed once each in text order.
    pub fn layout(
        &self,
        text: &str,
        font_id: &str,
        options: &LayoutOptions,
    ) -> Result<TextOutline, TextError> {
        check_options(options)?;
        let font = self.font(font_id).ok_or_else(|| TextError::UnknownFont {
            id: font_id.to_string(),
        })?;
        if !text.chars().any(needs_glyph) {
            return Err(TextError::EmptyText);
        }
        let face = font.face().ok_or(TextError::InvalidFont {
            reason: "not a TrueType or OpenType font",
        })?;

        // Characters shaping left without a glyph (glyph 0), by their index in the text.
        let mut missing: Vec<(usize, char)> = Vec::new();

        let cap_units = cap_height_units(&face);
        let scale = options.cap_height / cap_units;
        let line_units =
            f64::from(face.ascender()) - f64::from(face.descender()) + f64::from(face.line_gap());
        let line_step = line_units * scale * options.line_spacing;
        let tolerance_units = CHORD_ERROR_MM / scale;
        let tracking_units = options.letter_spacing / scale;

        let features: Vec<Feature> = if options.kerning {
            Vec::new()
        } else {
            vec![Feature::new(Tag::from_bytes(b"kern"), 0, ..)]
        };

        let mut glyphs = Vec::new();
        let mut lines = Vec::new();
        let mut char_start = 0usize;
        for (line_index, raw_line) in text.split('\n').enumerate() {
            let line_chars = raw_line.chars().count();
            let line_text = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let baseline = -(line_index as f64) * line_step;
            let first_glyph = glyphs.len();

            // Character index (in the whole text) of each byte offset in this line.
            let mut char_of_byte = vec![0usize; line_text.len() + 1];
            for (k, (byte, _)) in line_text.char_indices().enumerate() {
                char_of_byte[byte] = char_start + k;
            }

            // Glyphs with their origin and contours in font units, until the line is aligned.
            let mut placed: Vec<GlyphOutline> = Vec::new();
            let mut pen = 0.0f64;
            if !line_text.is_empty() {
                let mut buffer = UnicodeBuffer::new();
                buffer.push_str(line_text);
                buffer.guess_segment_properties();
                match options.direction {
                    Direction::Auto => {}
                    Direction::LeftToRight => {
                        buffer.set_direction(rustybuzz::Direction::LeftToRight)
                    }
                    Direction::RightToLeft => {
                        buffer.set_direction(rustybuzz::Direction::RightToLeft)
                    }
                }
                let shaped = rustybuzz::shape(&face, &features, buffer);
                let infos = shaped.glyph_infos();
                let positions = shaped.glyph_positions();
                if infos.iter().any(|info| info.glyph_id == 0) {
                    missing.extend(unshaped_characters(&face, line_text, infos, char_start));
                }
                for (i, (info, pos)) in infos.iter().zip(positions).enumerate() {
                    let glyph_id = info.glyph_id as u16;
                    let mut flat = Flattener::new(tolerance_units);
                    if glyph_id != 0 {
                        face.outline_glyph(GlyphId(glyph_id), &mut flat);
                    }
                    flat.finish();
                    let cluster = char_of_byte
                        .get(info.cluster as usize)
                        .copied()
                        .unwrap_or(char_start);
                    placed.push(GlyphOutline {
                        cluster,
                        line: line_index,
                        glyph_id,
                        origin: [pen + f64::from(pos.x_offset), f64::from(pos.y_offset)],
                        advance: f64::from(pos.x_advance) * scale,
                        contours: flat.contours,
                        bounds: None,
                    });
                    pen += f64::from(pos.x_advance);
                    let next_cluster = infos.get(i + 1).map(|n| n.cluster);
                    if next_cluster.is_some_and(|n| n != info.cluster) {
                        pen += tracking_units;
                    }
                }
            }

            let advance = pen * scale;
            let left = match options.align {
                Align::Left => 0.0,
                Align::Center => -advance / 2.0,
                Align::Right => -advance,
            };
            for mut glyph in placed {
                let [ox, oy] = glyph.origin;
                let to_mm =
                    |p: [f64; 2]| [left + (ox + p[0]) * scale, baseline + (oy + p[1]) * scale];
                for contour in &mut glyph.contours {
                    for p in contour.iter_mut() {
                        *p = to_mm(*p);
                    }
                }
                glyph.origin = to_mm([0.0, 0.0]);
                glyph.bounds = contour_bounds(&glyph.contours);
                glyphs.push(glyph);
            }
            lines.push(Line {
                baseline,
                left,
                advance,
                characters: char_start..char_start + line_chars,
                glyphs: first_glyph..glyphs.len(),
            });
            // The line's characters and the '\n' after it.
            char_start += line_chars + 1;
        }

        if !missing.is_empty() {
            missing.sort_unstable_by_key(|(index, _)| *index);
            let mut characters: Vec<char> = Vec::new();
            for (_, c) in missing {
                if !characters.contains(&c) {
                    characters.push(c);
                }
            }
            return Err(TextError::MissingGlyphs {
                font: font_id.to_string(),
                characters,
            });
        }

        Ok(TextOutline {
            font_id: font_id.to_string(),
            cap_height: options.cap_height,
            scale,
            glyphs,
            lines,
        })
    }
}

fn check_options(options: &LayoutOptions) -> Result<(), TextError> {
    let LayoutOptions {
        cap_height,
        line_spacing,
        letter_spacing,
        ..
    } = *options;
    if !(cap_height.is_finite() && (MIN_CAP_HEIGHT_MM..=MAX_CAP_HEIGHT_MM).contains(&cap_height)) {
        return Err(TextError::InvalidOption { what: "cap_height" });
    }
    if !(line_spacing.is_finite() && line_spacing >= 0.0) {
        return Err(TextError::InvalidOption {
            what: "line_spacing",
        });
    }
    if !letter_spacing.is_finite() {
        return Err(TextError::InvalidOption {
            what: "letter_spacing",
        });
    }
    Ok(())
}

/// The cap height in font units: the top of the font's 'H', or OS/2's cap height where it has no
/// 'H', or (with neither) 70% of the ascender. 'H' comes first because it's what a person
/// measures, and some fonts' OS/2 value is far off (Leckerli One's is 30% short).
fn cap_height_units(face: &rustybuzz::Face<'_>) -> f64 {
    // The top of the drawn curve, not of its control points.
    let h_top = face.glyph_index('H').and_then(|g| {
        let mut flat = Flattener::new(f64::from(face.units_per_em()) * 1e-5);
        face.outline_glyph(g, &mut flat);
        flat.finish();
        flat.contours
            .iter()
            .flatten()
            .map(|p| p[1])
            .reduce(f64::max)
            .filter(|y| *y > 0.0)
    });
    if let Some(top) = h_top {
        return top;
    }
    if let Some(cap) = face.capital_height().filter(|c| *c > 0) {
        return f64::from(cap);
    }
    let ascender = f64::from(face.ascender());
    if ascender > 0.0 {
        0.7 * ascender
    } else {
        0.7 * f64::from(face.units_per_em())
    }
}

/// The characters of the clusters shaping drew with glyph 0 (no glyph), with their index in the
/// whole text: in each such cluster, those that need a glyph and that the font's character map
/// lacks, or, when the map has them all (a substitution to glyph 0), every one that needs a glyph.
/// A cluster of spaces or invisible characters alone is never reported.
fn unshaped_characters(
    face: &rustybuzz::Face<'_>,
    line_text: &str,
    infos: &[rustybuzz::GlyphInfo],
    char_start: usize,
) -> Vec<(usize, char)> {
    let mut starts: Vec<usize> = infos.iter().map(|i| i.cluster as usize).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut out = Vec::new();
    for info in infos.iter().filter(|i| i.glyph_id == 0) {
        let start = info.cluster as usize;
        let end = starts
            .iter()
            .copied()
            .find(|s| *s > start)
            .unwrap_or(line_text.len());
        let Some(cluster) = line_text.get(start..end) else {
            continue;
        };
        let first = char_start + line_text[..start].chars().count();
        let drawn: Vec<(usize, char)> = cluster
            .chars()
            .enumerate()
            .filter(|(_, c)| needs_glyph(*c))
            .map(|(k, c)| (first + k, c))
            .collect();
        let unmapped: Vec<(usize, char)> = drawn
            .iter()
            .copied()
            .filter(|(_, c)| face.glyph_index(*c).is_none())
            .collect();
        out.extend(if unmapped.is_empty() { drawn } else { unmapped });
    }
    out
}

/// Whether a character must have a glyph of its own: not a control, a space or a default
/// ignorable (joiners, variation selectors, direction marks), which shaping handles without one.
fn needs_glyph(c: char) -> bool {
    if c.is_control() || c.is_whitespace() {
        return false;
    }
    let u = c as u32;
    let ignorable = matches!(
        u,
        0x00AD
            | 0x034F
            | 0x061C
            | 0x115F..=0x1160
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFF8
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    );
    !ignorable
}

fn contour_bounds(contours: &[Vec<[f64; 2]>]) -> Option<Rect> {
    let mut points = contours.iter().flatten();
    let first = points.next()?;
    let mut rect = Rect {
        min: *first,
        max: *first,
    };
    for p in points {
        rect.min = [rect.min[0].min(p[0]), rect.min[1].min(p[1])];
        rect.max = [rect.max[0].max(p[0]), rect.max[1].max(p[1])];
    }
    Some(rect)
}

/// Collects a glyph's outline as closed polylines, cutting each curve into as many equal steps
/// as Wang's bound says keep it within `tolerance` of the curve.
pub(crate) struct Flattener {
    tolerance: f64,
    pub(crate) contours: Vec<Vec<[f64; 2]>>,
    current: Vec<[f64; 2]>,
}

impl Flattener {
    pub(crate) fn new(tolerance: f64) -> Flattener {
        Flattener {
            tolerance,
            contours: Vec::new(),
            current: Vec::new(),
        }
    }

    fn last(&self) -> [f64; 2] {
        self.current.last().copied().unwrap_or([0.0, 0.0])
    }

    /// Ends the contour being drawn.
    pub(crate) fn finish(&mut self) {
        let mut contour = std::mem::take(&mut self.current);
        while contour.len() > 1 && contour.first() == contour.last() {
            contour.pop();
        }
        if contour.len() >= 3 {
            self.contours.push(contour);
        }
    }

    fn steps(&self, second_difference: f64, factor: f64) -> usize {
        // The chord of a step of h (in t) strays at most h² · max|B''| / 8 from the curve.
        let n = (factor * second_difference / self.tolerance).sqrt().ceil();
        if n.is_finite() {
            (n as usize).clamp(1, MAX_SEGMENTS_PER_CURVE)
        } else {
            1
        }
    }

    pub(crate) fn quad(&mut self, p1: [f64; 2], p2: [f64; 2]) {
        let p0 = self.last();
        let d = length([p0[0] - 2.0 * p1[0] + p2[0], p0[1] - 2.0 * p1[1] + p2[1]]);
        // max|B''| = 2|d|, so the error is h²|d|/4.
        let n = self.steps(d, 0.25);
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let u = 1.0 - t;
            self.current.push([
                u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
                u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
            ]);
        }
    }

    pub(crate) fn cubic(&mut self, p1: [f64; 2], p2: [f64; 2], p3: [f64; 2]) {
        let p0 = self.last();
        let d1 = length([p0[0] - 2.0 * p1[0] + p2[0], p0[1] - 2.0 * p1[1] + p2[1]]);
        let d2 = length([p1[0] - 2.0 * p2[0] + p3[0], p1[1] - 2.0 * p2[1] + p3[1]]);
        // max|B''| ≤ 6·max(|d1|, |d2|), so the error is at most h²·3·max/4.
        let n = self.steps(d1.max(d2), 0.75);
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let u = 1.0 - t;
            let (a, b, c, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.current.push([
                a * p0[0] + b * p1[0] + c * p2[0] + e * p3[0],
                a * p0[1] + b * p1[1] + c * p2[1] + e * p3[1],
            ]);
        }
    }
}

fn length(v: [f64; 2]) -> f64 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

impl OutlineBuilder for Flattener {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish();
        self.current.push([f64::from(x), f64::from(y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.current.push([f64::from(x), f64::from(y)]);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.quad([f64::from(x1), f64::from(y1)], [f64::from(x), f64::from(y)]);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.cubic(
            [f64::from(x1), f64::from(y1)],
            [f64::from(x2), f64::from(y2)],
            [f64::from(x), f64::from(y)],
        );
    }

    fn close(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The furthest any sample of the curve lies from the polyline.
    fn worst_error(polyline: &[[f64; 2]], curve: impl Fn(f64) -> [f64; 2]) -> f64 {
        let mut worst: f64 = 0.0;
        for k in 0..=2000 {
            let p = curve(k as f64 / 2000.0);
            let mut best = f64::INFINITY;
            for w in polyline.windows(2) {
                best = best.min(point_segment_distance(p, w[0], w[1]));
            }
            worst = worst.max(best);
        }
        worst
    }

    fn point_segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
        let ab = [b[0] - a[0], b[1] - a[1]];
        let len2 = ab[0] * ab[0] + ab[1] * ab[1];
        let t = if len2 == 0.0 {
            0.0
        } else {
            (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0)
        };
        length([p[0] - (a[0] + t * ab[0]), p[1] - (a[1] + t * ab[1])])
    }

    #[test]
    fn quadratic_within_tolerance() {
        let (p0, p1, p2) = ([0.0, 0.0], [5.0, 12.0], [10.0, 0.0]);
        let mut f = Flattener::new(0.02);
        f.current.push(p0);
        f.quad(p1, p2);
        let err = worst_error(&f.current, |t| {
            let u = 1.0 - t;
            [
                u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
                u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
            ]
        });
        assert!(err <= 0.02, "error {err}");
        // Adaptive: a flatter curve takes fewer steps.
        let mut flat = Flattener::new(0.02);
        flat.current.push(p0);
        flat.quad([5.0, 0.5], p2);
        assert!(flat.current.len() < f.current.len());
    }

    #[test]
    fn cubic_within_tolerance() {
        let (p0, p1, p2, p3) = ([0.0, 0.0], [0.0, 10.0], [10.0, -10.0], [10.0, 0.0]);
        let mut f = Flattener::new(0.02);
        f.current.push(p0);
        f.cubic(p1, p2, p3);
        let err = worst_error(&f.current, |t| {
            let u = 1.0 - t;
            let (a, b, c, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            [
                a * p0[0] + b * p1[0] + c * p2[0] + e * p3[0],
                a * p0[1] + b * p1[1] + c * p2[1] + e * p3[1],
            ]
        });
        assert!(err <= 0.02, "error {err}");
    }

    #[test]
    fn a_line_is_one_step() {
        let mut f = Flattener::new(0.02);
        f.current.push([0.0, 0.0]);
        f.quad([1.0, 1.0], [2.0, 2.0]);
        assert_eq!(f.current.len(), 2);
    }
}
