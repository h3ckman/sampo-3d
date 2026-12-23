// SPDX-License-Identifier: MPL-2.0
//! What the text generators share: laying out the text, its checks, and a plate that follows the
//! letters as one piece.

use sampo3d_generators::{BuildError, Finding, Mesh};
use sampo3d_geometry::{Join, Rect, Shape};
use sampo3d_text::{LayoutOptions, TextError, TextOutline, thin_strokes};

use crate::font_table::with_fonts;

/// Plan §5's thinnest printable stroke for letters `letter_height` tall, in millimeters: 0.8, or
/// 1.5 for letters under 10 mm.
pub fn min_stroke(letter_height: f64) -> f64 {
    if letter_height < 10.0 { 1.5 } else { 0.8 }
}

/// Text laid out at a cap height, as glyphs and as one welded region; the first line's baseline
/// is at Y = 0 and it starts at X = 0.
pub(crate) struct Laid {
    pub outline: TextOutline,
    pub shape: Shape,
}

pub(crate) fn lay_out(text: &str, font: &str, letter_height: f64) -> Result<Laid, TextError> {
    let options = LayoutOptions {
        cap_height: letter_height,
        ..LayoutOptions::default()
    };
    let outline = with_fonts(|table| table.layout(text, font, &options))?;
    let shape = outline.to_shape();
    Ok(Laid { outline, shape })
}

/// Each glyph of `outline` on its own, moved by `offset` and extruded `height` up from `z`: how
/// a preview draws raised letters, without the union that joins them. Glyphs that overlap (a
/// script font's joins) give overlapping shells; a space gives nothing. The welded letters'
/// gaps under [`sampo3d_text::WELD_GAP_MM`] stay open, which no one sees at that size.
pub(crate) fn glyph_meshes(
    outline: &TextOutline,
    offset: [f64; 2],
    height: f64,
    z: f64,
) -> Result<Vec<Mesh>, BuildError> {
    let mut meshes = Vec::new();
    for glyph in outline.glyph_shapes() {
        if glyph.is_empty() {
            continue;
        }
        let solid = glyph
            .translate(offset)
            .extrude(height)
            .translate([0.0, 0.0, z])
            .check()?;
        meshes.push(solid.to_mesh());
    }
    Ok(meshes)
}

/// The text's own findings: more than one line, an unknown font, missing glyphs or nothing to
/// draw (errors), and strokes too thin to print (a warning, `text.thin_strokes`, with
/// `min_stroke`, the glyph `clusters` and their `characters`).
pub(crate) fn text_findings(text: &str, font: &str, letter_height: f64) -> Vec<Finding> {
    if text.contains('\n') {
        return vec![Finding::error("text.multiple_lines").about("text")];
    }
    if with_fonts(|table| table.get(font)).is_none() {
        return vec![
            TextError::UnknownFont {
                id: font.to_owned(),
            }
            .finding()
            .about("font"),
        ];
    }
    let laid = match lay_out(text, font, letter_height) {
        Ok(laid) => laid,
        Err(e) => {
            let finding = e.finding().about("text");
            let finding = match e {
                TextError::MissingGlyphs { .. } => finding.about("font"),
                _ => finding,
            };
            return vec![finding];
        }
    };
    // Text of controls, joiners or zero-width characters lays out with nothing to draw.
    if laid.shape.is_empty() {
        return vec![TextError::EmptyText.finding().about("text")];
    }
    let stroke = min_stroke(letter_height);
    let Ok(thin) = thin_strokes(&laid.shape, &laid.outline, stroke) else {
        return Vec::new();
    };
    if thin.is_empty() {
        return Vec::new();
    }
    let mut clusters: Vec<usize> = thin.iter().flat_map(|p| p.clusters.clone()).collect();
    clusters.sort_unstable();
    clusters.dedup();
    let chars: Vec<char> = text.chars().collect();
    let characters: String = clusters.iter().filter_map(|&c| chars.get(c)).collect();
    vec![
        Finding::warning("text.thin_strokes")
            .with("min_stroke", stroke)
            .with("clusters", clusters)
            .with("characters", characters)
            .about("text")
            .about("font")
            .about("letter_height"),
    ]
}

/// The region `shape` covers with its holes filled: only its outer contours.
pub(crate) fn fill_holes(shape: &Shape) -> Shape {
    if shape.error().is_some() {
        return shape.clone();
    }
    let outers: Vec<Vec<[f64; 2]>> = shape
        .contours()
        .into_iter()
        .filter(|c| signed_area(c) > 0.0)
        .collect();
    Shape::polygons(&outers)
}

fn signed_area(contour: &[[f64; 2]]) -> f64 {
    let n = contour.len();
    (0..n)
        .map(|i| {
            let (a, b) = (contour[i], contour[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// A plate that follows the letters: `text` grown by `grow` millimeters with round corners, its
/// holes filled, simplified to [`PLATE_TOLERANCE_MM`], and every piece joined by bridges `bridge`
/// millimeters wide between nearest points (the shortest bridges that connect them all, starting
/// from the largest piece), so the plate is one piece: an i's dot or a second word joins.
pub fn plate_outline(text: &Shape, grow: f64, bridge: f64) -> Shape {
    let grown = simplify(
        &fill_holes(&text.offset(grow, Join::Round)),
        PLATE_TOLERANCE_MM,
    );
    simplify(&connect(grown, bridge), PLATE_TOLERANCE_MM)
}

/// How far a plate's simplified outline may stray from the grown letters, in millimeters: the
/// text's own chord error. A round offset's arcs are far finer than that, and every vertex they
/// keep makes the 3D union slower.
pub const PLATE_TOLERANCE_MM: f64 = 0.02;

/// `shape` with each contour simplified (Douglas–Peucker) to within `tolerance` millimeters.
pub(crate) fn simplify(shape: &Shape, tolerance: f64) -> Shape {
    if shape.error().is_some() {
        return shape.clone();
    }
    let contours: Vec<Vec<[f64; 2]>> = shape
        .contours()
        .into_iter()
        .map(|c| simplify_ring(&c, tolerance))
        .filter(|c| c.len() >= 3)
        .collect();
    Shape::polygons(&contours)
}

/// A closed contour simplified: split at its first point and the point furthest from it, and
/// each half simplified as an open line.
fn simplify_ring(ring: &[[f64; 2]], tolerance: f64) -> Vec<[f64; 2]> {
    let n = ring.len();
    if n < 4 {
        return ring.to_vec();
    }
    let far = (1..n)
        .max_by(|&a, &b| distance(ring[0], ring[a]).total_cmp(&distance(ring[0], ring[b])))
        .unwrap_or(n / 2);
    let mut first: Vec<[f64; 2]> = ring[..=far].to_vec();
    let mut second: Vec<[f64; 2]> = ring[far..].to_vec();
    second.push(ring[0]);
    first = simplify_line(&first, tolerance);
    second = simplify_line(&second, tolerance);
    first.pop();
    second.pop();
    first.extend(second);
    first
}

fn simplify_line(points: &[[f64; 2]], tolerance: f64) -> Vec<[f64; 2]> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        let mut worst = (0.0, 0usize);
        for i in a + 1..b {
            let d = segment_distance(points[i], points[a], points[b]);
            if d > worst.0 {
                worst = (d, i);
            }
        }
        if worst.0 > tolerance {
            keep[worst.1] = true;
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0)
    };
    distance(p, [a[0] + t * ab[0], a[1] + t * ab[1]])
}

/// Joins every piece of `shape` into one with bridges `width` wide: Prim's tree over the pieces,
/// from the largest, each step adding the piece nearest (point to point) to those joined so far.
/// A pair is only measured when their boxes are nearer than the best bridge found for the piece.
fn connect(shape: Shape, width: f64) -> Shape {
    if shape.error().is_some() {
        return shape;
    }
    let mut pieces = shape.decompose();
    if pieces.len() <= 1 {
        return shape;
    }
    pieces.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let n = pieces.len();
    let pts: Vec<Vec<[f64; 2]>> = pieces.iter().map(points).collect();
    let boxes: Vec<Option<Rect>> = pieces.iter().map(Shape::bounds).collect();
    let mut joined = vec![false; n];
    // For each piece not joined yet: its nearest bridge to a joined piece.
    let mut best: Vec<Option<Bridge>> = vec![None; n];
    let mut last = 0;
    joined[0] = true;
    let mut parts = vec![pieces[0].clone()];
    let radius = width / 2.0;
    for _ in 1..n {
        for k in 0..n {
            if joined[k] {
                continue;
            }
            let bound = best[k].map_or(f64::INFINITY, |b| b.0);
            if box_gap(&boxes[last], &boxes[k]) >= bound {
                continue;
            }
            if let Some(found) = closest(&pts[k], &pts[last])
                && found.0 < bound
            {
                best[k] = Some(found);
            }
        }
        let next = (0..n)
            .filter(|&k| !joined[k])
            .filter_map(|k| best[k].map(|b| (b.0, k)))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let Some((_, k)) = next else {
            break;
        };
        let (_, a, b) = best[k].expect("a bridge was found");
        joined[k] = true;
        last = k;
        parts.push(pieces[k].clone());
        parts.push(Shape::hull_all(&[
            Shape::circle(radius).translate(a),
            Shape::circle(radius).translate(b),
        ]));
    }
    fill_holes(&Shape::union_all(&parts))
}

/// A bridge: its length and its two ends.
type Bridge = (f64, [f64; 2], [f64; 2]);

/// The gap between two boxes (0 when they overlap); 0 when either is missing.
fn box_gap(a: &Option<Rect>, b: &Option<Rect>) -> f64 {
    let (Some(a), Some(b)) = (a, b) else {
        return 0.0;
    };
    let dx = (a.min[0] - b.max[0]).max(b.min[0] - a.max[0]).max(0.0);
    let dy = (a.min[1] - b.max[1]).max(b.min[1] - a.max[1]).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn points(shape: &Shape) -> Vec<[f64; 2]> {
    shape.contours().into_iter().flatten().collect()
}

/// The nearest pair of points, one from each set, and their distance.
fn closest(a: &[[f64; 2]], b: &[[f64; 2]]) -> Option<Bridge> {
    let mut best: Option<Bridge> = None;
    for p in a {
        for q in b {
            let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
            if best.is_none_or(|(bd, ..)| d < bd) {
                best = Some((d, *p, *q));
            }
        }
    }
    best.map(|(d, p, q)| (d.sqrt(), p, q))
}
