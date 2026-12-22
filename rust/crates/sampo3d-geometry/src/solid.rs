// SPDX-License-Identifier: MPL-2.0
//! [`Solid`]: a closed, manifold 3D body.

use manifold_rust::cancel::CancelToken;
use manifold_rust::csg_tree::CsgNode;
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use manifold_rust::progress::ProgressReporter;
use manifold_rust::types::{BooleanEngine, Error, MeshGL, OpType};
use sampo3d_generators::{BuildError, Context};
use sampo3d_mesh::{Bounds, Mesh};

use crate::{DEFAULT_SEGMENTS, GeometryError, segments_or_error};

/// A closed, manifold body in millimeters, Z up; possibly several pieces, possibly empty.
///
/// Every operation returns a new solid and none panics. A bad input (a non-finite number, a
/// negative size, a zero normal, a mesh that isn't closed) makes a *failed* solid: empty, carrying
/// a [`GeometryError`] that every solid made from it carries too, the first error winning. A zero
/// size makes an empty solid, which is not a failure.
#[derive(Clone)]
pub struct Solid {
    kernel: Manifold,
    error: Option<GeometryError>,
}

impl std::fmt::Debug for Solid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Solid")
            .field("triangles", &self.kernel.num_tri())
            .field("error", &self.error)
            .finish()
    }
}

impl Default for Solid {
    fn default() -> Solid {
        Solid::empty()
    }
}

fn invalid(what: &'static str) -> Solid {
    Solid::failed(GeometryError::InvalidInput { what })
}

fn all_finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

fn vec3(v: [f64; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

impl Solid {
    /// A solid from what the kernel returned, failed when its status isn't clean.
    pub(crate) fn from_kernel(kernel: Manifold) -> Solid {
        let error = match kernel.status() {
            Error::NoError => None,
            Error::Cancelled => Some(GeometryError::Cancelled),
            Error::NotManifold => Some(GeometryError::NotManifold),
            other => Some(GeometryError::Kernel {
                status: format!("{other:?}"),
            }),
        };
        Solid { kernel, error }
    }

    pub(crate) fn failed(error: GeometryError) -> Solid {
        Solid {
            kernel: Manifold::empty(),
            error: Some(error),
        }
    }

    /// The solid with nothing in it.
    pub fn empty() -> Solid {
        Solid {
            kernel: Manifold::empty(),
            error: None,
        }
    }

    /// A box from the origin to `size`.
    pub fn cube(size: [f64; 3]) -> Solid {
        Solid::boxed(size, false)
    }

    /// A box of `size` centered on the origin.
    pub fn cube_centered(size: [f64; 3]) -> Solid {
        Solid::boxed(size, true)
    }

    fn boxed(size: [f64; 3], center: bool) -> Solid {
        if !size.iter().all(|s| s.is_finite() && *s >= 0.0) {
            return invalid("cube.size");
        }
        if size.contains(&0.0) {
            return Solid::empty();
        }
        Solid::from_kernel(Manifold::cube(vec3(size), center))
    }

    /// A cylinder of `radius` standing on the XY plane at the origin, `height` tall, its round a
    /// [`DEFAULT_SEGMENTS`]-gon with a vertex on +X.
    pub fn cylinder(height: f64, radius: f64) -> Solid {
        Solid::cylinder_segments(height, radius, radius, DEFAULT_SEGMENTS)
    }

    /// A cone or frustum like [`Solid::cylinder`], `bottom_radius` at Z = 0 and `top_radius` at
    /// Z = `height`; either radius may be 0 for a point.
    pub fn cone(height: f64, bottom_radius: f64, top_radius: f64) -> Solid {
        Solid::cylinder_segments(height, bottom_radius, top_radius, DEFAULT_SEGMENTS)
    }

    /// [`Solid::cone`] with `segments` sides (at least 3).
    pub fn cylinder_segments(
        height: f64,
        bottom_radius: f64,
        top_radius: f64,
        segments: u32,
    ) -> Solid {
        if !all_finite(&[height, bottom_radius, top_radius])
            || height < 0.0
            || bottom_radius < 0.0
            || top_radius < 0.0
        {
            return invalid("cylinder.size");
        }
        let n = match segments_or_error(segments, "cylinder.segments") {
            Ok(n) => n,
            Err(e) => return Solid::failed(e),
        };
        if height == 0.0 || (bottom_radius == 0.0 && top_radius == 0.0) {
            return Solid::empty();
        }
        Solid::from_kernel(Manifold::cylinder(height, bottom_radius, top_radius, n))
    }

    /// A sphere of `radius` about the origin, with [`DEFAULT_SEGMENTS`] around its equator.
    pub fn sphere(radius: f64) -> Solid {
        Solid::sphere_segments(radius, DEFAULT_SEGMENTS)
    }

    /// A sphere of `radius` with `segments` around its equator: a subdivided octahedron, so the
    /// count is rounded up to a multiple of 4.
    pub fn sphere_segments(radius: f64, segments: u32) -> Solid {
        if !radius.is_finite() || radius < 0.0 {
            return invalid("sphere.radius");
        }
        let n = match segments_or_error(segments, "sphere.segments") {
            Ok(n) => n,
            Err(e) => return Solid::failed(e),
        };
        if radius == 0.0 {
            return Solid::empty();
        }
        Solid::from_kernel(Manifold::sphere(radius, n))
    }

    /// A solid from a closed, manifold, outward-wound mesh; anything else, or a position that
    /// isn't finite, fails with [`GeometryError::NotManifold`] or
    /// [`GeometryError::InvalidInput`]. Exactly equal positions are welded first, so an
    /// unindexed mesh (an STL's) is accepted, and a mesh wound inside out as a whole is turned
    /// the right way out. An empty mesh is an empty solid.
    pub fn from_mesh(mesh: &Mesh) -> Solid {
        if mesh.triangles.is_empty() {
            return Solid::empty();
        }
        if !mesh.indices_valid() {
            return Solid::failed(GeometryError::NotManifold);
        }
        if !mesh.positions.iter().flatten().all(|c| c.is_finite()) {
            return invalid("mesh.positions");
        }
        let mut welded = mesh.welded();
        if !welded.is_watertight() {
            return Solid::failed(GeometryError::NotManifold);
        }
        if welded.signed_volume() < 0.0 {
            welded = welded.flipped();
        }
        let gl = MeshGL {
            num_prop: 3,
            vert_properties: welded.positions.iter().flatten().copied().collect(),
            tri_verts: welded.flat_indices(),
            ..MeshGL::default()
        };
        Solid::from_kernel(Manifold::from_mesh_gl(&gl))
    }

    /// The convex hull of `points`; fewer than four points, or all of them in one plane, give an
    /// empty solid.
    pub fn hull_points(points: &[[f64; 3]]) -> Solid {
        if !points.iter().flatten().all(|c| c.is_finite()) {
            return invalid("hull.points");
        }
        if points.len() < 4 {
            return Solid::empty();
        }
        let points: Vec<Vec3> = points.iter().map(|p| vec3(*p)).collect();
        Solid::from_kernel(Manifold::hull(&points)).or_empty_if_flat()
    }

    /// The convex hull.
    pub fn hull(&self) -> Solid {
        Solid::hull_all(std::slice::from_ref(self))
    }

    /// The convex hull of every solid together.
    pub fn hull_all(solids: &[Solid]) -> Solid {
        if let Some(failed) = solids.iter().find(|s| s.error.is_some()) {
            return failed.clone();
        }
        let kernels: Vec<Manifold> = solids.iter().map(|s| s.kernel.clone()).collect();
        Solid::from_kernel(Manifold::hull_manifolds(&kernels)).or_empty_if_flat()
    }

    fn or_empty_if_flat(self) -> Solid {
        if self.error.is_none() && !self.kernel.is_empty() && self.kernel.volume() <= 0.0 {
            Solid::empty()
        } else {
            self
        }
    }

    /// The error this solid carries, if it failed.
    pub fn error(&self) -> Option<&GeometryError> {
        self.error.as_ref()
    }

    /// The solid, or the error it carries. In a build, `solid.check()?` turns the error into a
    /// `BuildError`.
    pub fn check(self) -> Result<Solid, GeometryError> {
        match self.error {
            Some(e) => Err(e),
            None => Ok(self),
        }
    }

    /// Whether the solid holds nothing (a failed solid is empty too).
    pub fn is_empty(&self) -> bool {
        self.kernel.is_empty()
    }

    /// Cubic millimeters.
    pub fn volume(&self) -> f64 {
        self.kernel.volume()
    }

    /// Square millimeters.
    pub fn surface_area(&self) -> f64 {
        self.kernel.surface_area()
    }

    /// The number of triangles in its surface.
    pub fn triangle_count(&self) -> usize {
        self.kernel.num_tri()
    }

    /// The box around the solid, or `None` when it's empty.
    pub fn bounds(&self) -> Option<Bounds> {
        if self.kernel.is_empty() {
            return None;
        }
        let b = self.kernel.bounding_box();
        Some(Bounds {
            min: [b.min.x as f32, b.min.y as f32, b.min.z as f32],
            max: [b.max.x as f32, b.max.y as f32, b.max.z as f32],
        })
    }

    /// The box around the solid in full precision: `(min, max)`, or `None` when it's empty.
    pub fn bounds_f64(&self) -> Option<([f64; 3], [f64; 3])> {
        if self.kernel.is_empty() {
            return None;
        }
        let b = self.kernel.bounding_box();
        Some(([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]))
    }

    /// The separate pieces, each a solid; none for an empty solid.
    pub fn decompose(&self) -> Vec<Solid> {
        if self.error.is_some() {
            return vec![self.clone()];
        }
        self.kernel
            .decompose()
            .into_iter()
            .map(Solid::from_kernel)
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// How many separate pieces the solid has.
    pub fn piece_count(&self) -> usize {
        if self.kernel.is_empty() {
            return 0;
        }
        self.kernel.decompose().len()
    }

    /// The triangles, wound outward, with each position once: watertight unless the solid is
    /// empty. A failed solid gives an empty mesh.
    pub fn to_mesh(&self) -> Mesh {
        if self.kernel.is_empty() {
            return Mesh::default();
        }
        let gl = self.kernel.get_mesh_gl(-1);
        let stride = (gl.num_prop as usize).max(3);
        let count = gl.vert_properties.len() / stride;
        // Vertices split for properties are merged back to one position each.
        let mut target: Vec<u32> = (0..count as u32).collect();
        for (&from, &to) in gl.merge_from_vert.iter().zip(&gl.merge_to_vert) {
            if (from as usize) < count && (to as usize) < count {
                target[from as usize] = to;
            }
        }
        let mut index = vec![u32::MAX; count];
        let mut positions = Vec::new();
        for (v, slot) in index.iter_mut().enumerate() {
            if target[v] as usize == v {
                let p = &gl.vert_properties[v * stride..v * stride + 3];
                *slot = positions.len() as u32;
                positions.push([p[0], p[1], p[2]]);
            }
        }
        let triangles = gl
            .tri_verts
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                [0, 1, 2].map(|k| {
                    let v = target.get(t[k] as usize).copied().unwrap_or(t[k]);
                    index.get(v as usize).copied().unwrap_or(u32::MAX)
                })
            })
            .collect();
        Mesh::new(positions, triangles)
    }

    fn with(&self, other: &Solid, op: OpType) -> Solid {
        match (&self.error, &other.error) {
            (Some(_), _) => self.clone(),
            (_, Some(_)) => other.clone(),
            _ => Solid::from_kernel(self.kernel.boolean_with_engine(
                &other.kernel,
                op,
                BooleanEngine::Exact,
            )),
        }
    }

    fn map(&self, f: impl FnOnce(&Manifold) -> Manifold) -> Solid {
        match &self.error {
            Some(_) => self.clone(),
            None if self.kernel.is_empty() => self.clone(),
            None => Solid::from_kernel(f(&self.kernel)),
        }
    }

    /// The volume in either solid.
    pub fn union(&self, other: &Solid) -> Solid {
        self.with(other, OpType::Add)
    }

    /// The volume in this solid and not in `other`.
    pub fn difference(&self, other: &Solid) -> Solid {
        self.with(other, OpType::Subtract)
    }

    /// The volume in both solids.
    pub fn intersection(&self, other: &Solid) -> Solid {
        self.with(other, OpType::Intersect)
    }

    /// Every solid together in one batch, which joins pieces that don't touch without a boolean;
    /// no solids give an empty one.
    pub fn union_all(solids: &[Solid]) -> Solid {
        Solid::batch(solids, None)
    }

    /// This solid with every cutter taken away, the cutters joined in one batch first.
    pub fn difference_all(&self, cutters: &[Solid]) -> Solid {
        self.difference(&Solid::union_all(cutters))
    }

    /// [`Solid::union_all`] that stops between its booleans once `cx` is cancelled, with
    /// `BuildError::Cancelled`; a failed solid gives `BuildError::Failed`.
    pub fn union_all_checked(solids: &[Solid], cx: &Context) -> Result<Solid, BuildError> {
        cx.checkpoint()?;
        let joined = Solid::batch(solids, Some(cx));
        cx.checkpoint()?;
        Ok(joined.check()?)
    }

    /// [`Solid::difference_all`] that stops between its booleans once `cx` is cancelled.
    pub fn difference_all_checked(
        &self,
        cutters: &[Solid],
        cx: &Context,
    ) -> Result<Solid, BuildError> {
        let cutter = Solid::union_all_checked(cutters, cx)?;
        let cut = self.difference(&cutter);
        cx.checkpoint()?;
        Ok(cut.check()?)
    }

    fn batch(solids: &[Solid], cx: Option<&Context>) -> Solid {
        if let Some(failed) = solids.iter().find(|s| s.error.is_some()) {
            return failed.clone();
        }
        let live: Vec<&Solid> = solids.iter().filter(|s| !s.is_empty()).collect();
        match live.len() {
            0 => return Solid::empty(),
            1 => return live[0].clone(),
            _ => {}
        }
        let leaves = live
            .iter()
            .map(|s| CsgNode::leaf(s.kernel.as_impl().clone()))
            .collect();
        let tree = CsgNode::op_n(OpType::Add, leaves);
        let joined = match cx {
            None => tree.evaluate(),
            Some(cx) => {
                // The kernel's own token is its flag alone, so the context's flag reaches it
                // through the progress callback, which runs as each boolean in the batch begins.
                let token = CancelToken::new();
                if cx.is_cancelled() {
                    token.cancel();
                }
                let flag = cx.cancel_flag().clone();
                let relay = token.clone();
                let reporter = ProgressReporter::new(move |_, _| {
                    if flag.is_cancelled() {
                        relay.cancel();
                    }
                });
                tree.evaluate_with_token_and_progress(Some(&token), Some(&reporter))
            }
        };
        Solid::from_kernel(Manifold::from_impl(joined))
    }

    /// The solid moved by `offset`, in millimeters.
    pub fn translate(&self, offset: [f64; 3]) -> Solid {
        if self.error.is_some() {
            return self.clone();
        }
        if !all_finite(&offset) {
            return invalid("translate.offset");
        }
        self.map(|m| m.translate(vec3(offset)))
    }

    /// Turns by `degrees` about X, then Y, then Z, through the origin; right-handed.
    pub fn rotate(&self, degrees: [f64; 3]) -> Solid {
        if self.error.is_some() {
            return self.clone();
        }
        if !all_finite(&degrees) {
            return invalid("rotate.degrees");
        }
        // Whole turns are dropped first: the kernel's degree sine overflows past about 8e20 degrees.
        let [x, y, z] = degrees.map(|d| d % 360.0);
        self.map(|m| m.rotate(x, y, z))
    }

    /// Scales about the origin. A negative factor mirrors; a zero factor flattens the solid to
    /// nothing (an empty solid).
    pub fn scale(&self, factors: [f64; 3]) -> Solid {
        if self.error.is_some() {
            return self.clone();
        }
        if !all_finite(&factors) {
            return invalid("scale.factors");
        }
        if factors.contains(&0.0) {
            return self.map(|_| Manifold::empty());
        }
        self.map(|m| m.scale(vec3(factors)))
    }

    /// Mirrors across the plane through the origin whose normal is `normal`.
    pub fn mirror(&self, normal: [f64; 3]) -> Solid {
        if self.error.is_some() {
            return self.clone();
        }
        if !crate::usable_normal(&normal) {
            return invalid("mirror.normal");
        }
        self.map(|m| m.mirror(vec3(normal)))
    }

    /// Cuts the solid by the plane of points `p` with `p · n̂ = offset`, `n̂` being `normal` made
    /// unit length: `(above, below)`, `above` on the side `normal` points to. The two together
    /// make the whole.
    pub fn split_by_plane(&self, normal: [f64; 3], offset: f64) -> (Solid, Solid) {
        if self.error.is_some() {
            return (self.clone(), self.clone());
        }
        if !crate::usable_normal(&normal) || !offset.is_finite() {
            let failed = invalid("plane");
            return (failed.clone(), failed);
        }
        if self.is_empty() {
            return (self.clone(), self.clone());
        }
        let (above, below) = self.kernel.split_by_plane(vec3(normal), offset);
        (Solid::from_kernel(above), Solid::from_kernel(below))
    }

    /// What's on the side of the plane `normal` points to (as [`Solid::split_by_plane`]).
    pub fn trim_by_plane(&self, normal: [f64; 3], offset: f64) -> Solid {
        if self.error.is_some() {
            return self.clone();
        }
        if !crate::usable_normal(&normal) || !offset.is_finite() {
            return invalid("plane");
        }
        self.map(|m| m.trim_by_plane(vec3(normal), offset))
    }
}
