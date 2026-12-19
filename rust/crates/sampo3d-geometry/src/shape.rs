// SPDX-License-Identifier: MPL-2.0
//! [`Shape`]: a 2D region in the XY plane, for extruding and revolving.

use clipper2_rust::{FillRule, PathD, PathsD, Point, union_subjects_d};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{OpType, Polygons};

use crate::{
    DEFAULT_SEGMENTS, GeometryError, MAX_DIVISIONS, MAX_SWEPT_VERTICES, Solid, segments_or_error,
};

fn vertex_count(polygons: &Polygons) -> usize {
    polygons.iter().map(Vec::len).sum()
}

/// Decimal places the 2D kernel keeps (its grid is 10⁻⁸ mm), as the Manifold port uses.
const PRECISION: i32 = 8;

/// The miter limit of [`Join::Miter`], in multiples of the offset: corners sharper than about 60°
/// are cut square past it.
pub const MITER_LIMIT: f64 = 2.0;

/// The most an extrusion may twist, in degrees either way; more is an invalid input.
pub const MAX_TWIST_DEGREES: f64 = 1e9;

/// How [`Shape::offset`] fills the corners it grows around.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Join {
    /// Arcs of a [`DEFAULT_SEGMENTS`]-gon.
    Round,
    /// Sharp corners, cut square past [`MITER_LIMIT`].
    Miter,
    /// Corners cut square at the offset distance.
    Square,
}

/// A twist and a taper for [`Shape::extrude_with`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extrude {
    /// Degrees the top turns counter-clockwise about Z, relative to the bottom.
    pub twist_degrees: f64,
    /// The top's scale in X and Y, relative to the bottom; `[0, 0]` makes a point.
    pub scale_top: [f64; 2],
    /// Extra slices between bottom and top, so a twist follows a curve; 0 for none, at most
    /// [`MAX_DIVISIONS`](crate::MAX_DIVISIONS).
    pub divisions: u32,
}

impl Default for Extrude {
    fn default() -> Extrude {
        Extrude {
            twist_degrees: 0.0,
            scale_top: [1.0, 1.0],
            divisions: 0,
        }
    }
}

/// The box around a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// The lowest X and Y.
    pub min: [f64; 2],
    /// The highest X and Y.
    pub max: [f64; 2],
}

impl Rect {
    /// Width and depth.
    pub fn size(&self) -> [f64; 2] {
        [self.max[0] - self.min[0], self.max[1] - self.min[1]]
    }
}

/// A 2D region in millimeters in the XY plane: outer contours counter-clockwise, holes
/// clockwise, never self-intersecting.
///
/// Every operation returns a new shape and none panics. A bad input (a non-finite number, a
/// negative size) makes a *failed* shape: empty, carrying a [`GeometryError`] that every shape or
/// solid made from it carries too. A zero size makes an empty shape, which is not a failure.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    section: CrossSection,
    error: Option<GeometryError>,
}

impl Shape {
    fn from_section(section: CrossSection) -> Shape {
        Shape {
            section,
            error: None,
        }
    }

    pub(crate) fn failed(error: GeometryError) -> Shape {
        Shape {
            section: CrossSection::default(),
            error: Some(error),
        }
    }

    /// The region with nothing in it.
    pub fn empty() -> Shape {
        Shape::default()
    }

    /// A `size[0]` × `size[1]` rectangle with one corner at the origin, in the first quadrant.
    pub fn rectangle(size: [f64; 2]) -> Shape {
        Shape::rect(size, false, "rectangle.size")
    }

    /// A `size[0]` × `size[1]` rectangle centered on the origin.
    pub fn rectangle_centered(size: [f64; 2]) -> Shape {
        Shape::rect(size, true, "rectangle.size")
    }

    fn rect(size: [f64; 2], center: bool, what: &'static str) -> Shape {
        if !size.iter().all(|s| s.is_finite() && *s >= 0.0) {
            return Shape::failed(GeometryError::InvalidInput { what });
        }
        if size.contains(&0.0) {
            return Shape::empty();
        }
        Shape::from_section(CrossSection::square_vec2(
            Vec2::new(size[0], size[1]),
            center,
        ))
    }

    /// A rectangle like [`Shape::rectangle`] whose corners are quarter circles of `radius`, each a
    /// quarter of a [`DEFAULT_SEGMENTS`]-gon. The radius is capped at half the shorter side; a
    /// radius of 0 gives square corners.
    pub fn rounded_rectangle(size: [f64; 2], radius: f64) -> Shape {
        if !radius.is_finite() || radius < 0.0 {
            return Shape::failed(GeometryError::InvalidInput {
                what: "rounded_rectangle.radius",
            });
        }
        let square = Shape::rect(size, false, "rounded_rectangle.size");
        if square.error.is_some() || square.is_empty() || radius == 0.0 {
            return square;
        }
        let r = radius.min(size[0] / 2.0).min(size[1] / 2.0);
        let quarter = (DEFAULT_SEGMENTS / 4) as usize;
        let centres = [
            ([size[0] - r, r], 270.0),
            ([size[0] - r, size[1] - r], 0.0),
            ([r, size[1] - r], 90.0),
            ([r, r], 180.0),
        ];
        let mut points = Vec::with_capacity(4 * (quarter + 1));
        for (c, start) in centres {
            for k in 0..=quarter {
                let phi = start + 90.0 * k as f64 / quarter as f64;
                points.push(Vec2::new(
                    c[0] + r * manifold_rust::types::cosd(phi),
                    c[1] + r * manifold_rust::types::sind(phi),
                ));
            }
        }
        Shape::from_section(CrossSection::hull_points(&points))
    }

    /// A circle of `radius` about the origin: a regular [`DEFAULT_SEGMENTS`]-gon with a vertex on
    /// +X.
    pub fn circle(radius: f64) -> Shape {
        Shape::circle_segments(radius, DEFAULT_SEGMENTS)
    }

    /// A circle of `radius` as a regular polygon of `segments` sides (at least 3), a vertex on +X.
    pub fn circle_segments(radius: f64, segments: u32) -> Shape {
        if !radius.is_finite() || radius < 0.0 {
            return Shape::failed(GeometryError::InvalidInput {
                what: "circle.radius",
            });
        }
        let n = match segments_or_error(segments, "circle.segments") {
            Ok(n) => n,
            Err(e) => return Shape::failed(e),
        };
        if radius == 0.0 {
            return Shape::empty();
        }
        Shape::from_section(CrossSection::circle(radius, n))
    }

    /// One contour, wound either way. A self-intersecting contour is filled where it winds
    /// around a point at all (non-zero fill); fewer than three points make an empty shape.
    pub fn polygon(points: &[[f64; 2]]) -> Shape {
        Shape::polygons(&[points.to_vec()])
    }

    /// Contours under the non-zero fill rule: a point is inside when the contours wind around it
    /// a non-zero number of times, so a hole is a contour wound against its outline (as fonts
    /// draw them). Overlapping outlines merge.
    pub fn polygons(contours: &[Vec<[f64; 2]>]) -> Shape {
        if !contours
            .iter()
            .flatten()
            .all(|p| p[0].is_finite() && p[1].is_finite())
        {
            return Shape::failed(GeometryError::InvalidInput {
                what: "polygon.points",
            });
        }
        let paths: PathsD = contours
            .iter()
            .filter(|c| c.len() >= 3)
            .map(|c| c.iter().map(|p| Point::new(p[0], p[1])).collect::<PathD>())
            .collect();
        if paths.is_empty() {
            return Shape::empty();
        }
        let filled = union_subjects_d(&paths, FillRule::NonZero, PRECISION);
        let polygons: Polygons = filled
            .iter()
            .map(|path| path.iter().map(|p| Vec2::new(p.x, p.y)).collect())
            .collect();
        Shape::from_section(CrossSection::new(polygons))
    }

    /// The contours, outer counter-clockwise and holes clockwise.
    pub fn contours(&self) -> Vec<Vec<[f64; 2]>> {
        self.section
            .to_polygons()
            .iter()
            .map(|c| c.iter().map(|p| [p.x, p.y]).collect())
            .collect()
    }

    /// Whether the region holds nothing (a failed shape is empty too).
    pub fn is_empty(&self) -> bool {
        self.section.is_empty() || self.area() == 0.0
    }

    /// The error this shape carries, if it failed.
    pub fn error(&self) -> Option<&GeometryError> {
        self.error.as_ref()
    }

    /// The shape, or the error it carries.
    pub fn check(self) -> Result<Shape, GeometryError> {
        match self.error {
            Some(e) => Err(e),
            None => Ok(self),
        }
    }

    /// Square millimeters.
    pub fn area(&self) -> f64 {
        self.section.area()
    }

    /// The box around the region, or `None` when it's empty.
    pub fn bounds(&self) -> Option<Rect> {
        if self.section.is_empty() {
            return None;
        }
        let r = self.section.bounds();
        Some(Rect {
            min: [r.min.x, r.min.y],
            max: [r.max.x, r.max.y],
        })
    }

    /// The separate pieces: each outline with its holes.
    pub fn decompose(&self) -> Vec<Shape> {
        if self.error.is_some() {
            return vec![self.clone()];
        }
        self.section
            .decompose()
            .into_iter()
            .map(Shape::from_section)
            .collect()
    }

    fn with(
        &self,
        other: &Shape,
        f: impl FnOnce(&CrossSection, &CrossSection) -> CrossSection,
    ) -> Shape {
        match (&self.error, &other.error) {
            (Some(_), _) => self.clone(),
            (_, Some(_)) => other.clone(),
            _ => Shape::from_section(f(&self.section, &other.section)),
        }
    }

    fn map(&self, f: impl FnOnce(&CrossSection) -> CrossSection) -> Shape {
        match &self.error {
            Some(_) => self.clone(),
            None => Shape::from_section(f(&self.section)),
        }
    }

    /// The region in either shape.
    pub fn union(&self, other: &Shape) -> Shape {
        self.with(other, |a, b| a.union(b))
    }

    /// The region in this shape and not in `other`.
    pub fn difference(&self, other: &Shape) -> Shape {
        self.with(other, |a, b| a.difference(b))
    }

    /// The region in both shapes.
    pub fn intersection(&self, other: &Shape) -> Shape {
        self.with(other, |a, b| a.intersection(b))
    }

    /// Every shape together, in one pass; no shapes give an empty one.
    pub fn union_all(shapes: &[Shape]) -> Shape {
        if let Some(failed) = shapes.iter().find(|s| s.error.is_some()) {
            return failed.clone();
        }
        let sections: Vec<CrossSection> = shapes.iter().map(|s| s.section.clone()).collect();
        Shape::from_section(CrossSection::batch_boolean(&sections, OpType::Add))
    }

    /// The shape moved by `offset`, in millimeters.
    pub fn translate(&self, offset: [f64; 2]) -> Shape {
        if self.error.is_some() {
            return self.clone();
        }
        if !offset.iter().all(|v| v.is_finite()) {
            return Shape::failed(GeometryError::InvalidInput {
                what: "translate.offset",
            });
        }
        self.map(|s| s.translate(Vec2::new(offset[0], offset[1])))
    }

    /// Turns counter-clockwise about the origin.
    pub fn rotate(&self, degrees: f64) -> Shape {
        if self.error.is_some() {
            return self.clone();
        }
        if !degrees.is_finite() {
            return Shape::failed(GeometryError::InvalidInput {
                what: "rotate.degrees",
            });
        }
        // Whole turns are dropped first: the kernel's degree sine overflows past about 8e20 degrees.
        self.map(|s| s.rotate(degrees % 360.0))
    }

    /// Scales about the origin. A negative factor mirrors; a zero factor flattens the shape to
    /// nothing (an empty shape).
    pub fn scale(&self, factors: [f64; 2]) -> Shape {
        if self.error.is_some() {
            return self.clone();
        }
        if !factors.iter().all(|v| v.is_finite()) {
            return Shape::failed(GeometryError::InvalidInput {
                what: "scale.factors",
            });
        }
        if factors.contains(&0.0) {
            return self.map(|_| CrossSection::default());
        }
        self.map(|s| s.scale(Vec2::new(factors[0], factors[1])))
    }

    /// Mirrors across the line through the origin whose normal is `normal`; a zero normal is an
    /// invalid input.
    pub fn mirror(&self, normal: [f64; 2]) -> Shape {
        if self.error.is_some() {
            return self.clone();
        }
        if !crate::usable_normal(&normal) {
            return Shape::failed(GeometryError::InvalidInput {
                what: "mirror.normal",
            });
        }
        self.map(|s| s.mirror(Vec2::new(normal[0], normal[1])))
    }

    /// Grows the region by `delta` millimeters (shrinks it when negative), filling corners as
    /// `join` says. Round joins use arcs of a [`DEFAULT_SEGMENTS`]-gon.
    pub fn offset(&self, delta: f64, join: Join) -> Shape {
        if self.error.is_some() {
            return self.clone();
        }
        if !delta.is_finite() {
            return Shape::failed(GeometryError::InvalidInput {
                what: "offset.delta",
            });
        }
        let code = match join {
            Join::Square => 0,
            Join::Round => 1,
            Join::Miter => 2,
        };
        self.map(|s| s.offset_with_params(delta, code, MITER_LIMIT, DEFAULT_SEGMENTS as i32))
    }

    /// The convex hull.
    pub fn hull(&self) -> Shape {
        Shape::hull_all(std::slice::from_ref(self))
    }

    /// The convex hull of every shape together.
    pub fn hull_all(shapes: &[Shape]) -> Shape {
        if let Some(failed) = shapes.iter().find(|s| s.error.is_some()) {
            return failed.clone();
        }
        let sections: Vec<CrossSection> = shapes.iter().map(|s| s.section.clone()).collect();
        let hull = CrossSection::hull_cross_sections(&sections);
        // The kernel leaves a degenerate hull (under three points, or all on a line) as one
        // contour without area; that region is empty.
        if hull.area() <= 0.0 {
            return Shape::empty();
        }
        Shape::from_section(hull)
    }

    /// The region swept straight up from Z = 0 to `height`. A zero height or an empty shape
    /// gives an empty solid.
    pub fn extrude(&self, height: f64) -> Solid {
        self.extrude_with(height, Extrude::default())
    }

    /// [`Shape::extrude`] with a twist and a taper.
    pub fn extrude_with(&self, height: f64, options: Extrude) -> Solid {
        if let Some(e) = &self.error {
            return Solid::failed(e.clone());
        }
        if !height.is_finite() || height < 0.0 {
            return Solid::failed(GeometryError::InvalidInput {
                what: "extrude.height",
            });
        }
        if !options.twist_degrees.is_finite()
            || options.twist_degrees.abs() > MAX_TWIST_DEGREES
            || !options.scale_top.iter().all(|s| s.is_finite() && *s >= 0.0)
            || options.divisions > MAX_DIVISIONS
        {
            return Solid::failed(GeometryError::InvalidInput {
                what: "extrude.options",
            });
        }
        if height == 0.0 || self.is_empty() {
            return Solid::empty();
        }
        let polygons = self.section.to_polygons();
        let slices = options.divisions as usize + 2;
        if vertex_count(&polygons).saturating_mul(slices) > MAX_SWEPT_VERTICES {
            return Solid::failed(GeometryError::InvalidInput {
                what: "extrude.too_large",
            });
        }
        Solid::from_kernel(Manifold::extrude(
            &polygons,
            height,
            options.divisions as i32,
            options.twist_degrees,
            Vec2::new(options.scale_top[0], options.scale_top[1]),
        ))
    }

    /// The region turned a full circle about the Y axis, which becomes Z: X is the radius and Y
    /// the height. What lies at negative X is cut away. The sweep is a [`DEFAULT_SEGMENTS`]-gon.
    pub fn revolve(&self) -> Solid {
        self.revolve_with(360.0, DEFAULT_SEGMENTS)
    }

    /// [`Shape::revolve`] through `degrees` (counter-clockwise from +X, up to 360) with
    /// `segments` for a full turn; a part turn takes its share of them.
    pub fn revolve_with(&self, degrees: f64, segments: u32) -> Solid {
        if let Some(e) = &self.error {
            return Solid::failed(e.clone());
        }
        if !degrees.is_finite() || degrees < 0.0 {
            return Solid::failed(GeometryError::InvalidInput {
                what: "revolve.degrees",
            });
        }
        let n = match segments_or_error(segments, "revolve.segments") {
            Ok(n) => n,
            Err(e) => return Solid::failed(e),
        };
        let half_right = self.intersection(&Shape::rect_covering_positive_x(self.bounds()));
        if degrees == 0.0 || half_right.is_empty() {
            return Solid::empty();
        }
        let degrees = degrees.min(360.0);
        // The kernel spreads its count over the swept angle, so a part turn gets its share (at
        // least 3, below which the kernel picks its own).
        let steps = ((n as f64 * degrees / 360.0).round() as i32).max(3);
        let polygons = half_right.section.to_polygons();
        if vertex_count(&polygons).saturating_mul(steps as usize + 1) > MAX_SWEPT_VERTICES {
            return Solid::failed(GeometryError::InvalidInput {
                what: "revolve.too_large",
            });
        }
        Solid::from_kernel(Manifold::revolve(&polygons, steps, degrees))
    }

    /// A rectangle over every point of `bounds` at X ≥ 0.
    fn rect_covering_positive_x(bounds: Option<Rect>) -> Shape {
        match bounds {
            Some(b) if b.max[0] > 0.0 => {
                let pad = 1.0 + b.size()[1];
                Shape::rectangle([b.max[0] + pad, b.size()[1] + 2.0 * pad])
                    .translate([0.0, b.min[1] - pad])
            }
            _ => Shape::empty(),
        }
    }
}
