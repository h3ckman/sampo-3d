// SPDX-License-Identifier: MPL-2.0
//! The family's one mesh type: indexed triangles in millimeters, Z up, counter-clockwise seen
//! from outside.
//!
//! The readers, the geometry core, the generators and the renderer share it. Positions are `f32`
//! (what the renderer, the Swift `ViewportMesh` and Manifold's `MeshGL` carry); every measure is
//! summed in `f64`, so a part's volume and bounds hold the quality bars (0.1 %, 1 µm) at printer
//! sizes.
//!
//! No measure panics: a triangle whose index is past the end of `positions` is skipped by the
//! sums and makes the mesh not watertight.
//!
//! **The mesh tools** turn a scan into a printable mesh: [`Mesh::converted`] (units and up axis),
//! [`Mesh::repaired`] (weld, clean, orient, close), [`Mesh::cut`] (a flat base, with
//! [`Mesh::suggested_base`]), [`Mesh::decimated`], [`Mesh::scaled`] and [`Mesh::centered_on_bed`],
//! and [`Recipe`], which replays them from a `MeshRecipe` (forge-ios
//! `spec/mesh-recipe.schema.json`, format 1). They work on any triangles, manifold or not, and
//! compute in `f64`: each call rounds its result to `f32` once, and a recipe rounds once at its
//! end. A triangle with an index out of range is left out.
//!
//! **Surface extraction:** [`Mesh::isosurface`] turns a grid of samples (a density, a signed
//! distance) into a closed surface, by marching cubes over the grid padded with empty space.
//!
//! ```
//! use sampo3d_mesh::{Mesh, Plane, RepairOptions};
//!
//! let cube = Mesh::axis_box([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
//! let (based, report) = cube.cut(&Plane::horizontal(2.5));
//! assert_eq!(report.capped_loops, 1);
//! assert!(based.health().is_watertight());
//! assert!((based.signed_volume() - 750.0).abs() < 1e-3);
//! let (repaired, _) = based.repaired(&RepairOptions::default());
//! assert!(repaired.is_watertight());
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod cut;
mod decimate;
mod isosurface;
mod recipe;
mod repair;
mod samples;
mod soup;
mod topology;
mod transform;
mod triangulate;

use std::collections::HashMap;

pub use cut::{CutReport, Plane};
pub use isosurface::{Inside, IsoGrid, IsoGridError, VERTICES_PER_POINT};
pub use recipe::{Operation, RECIPE_FORMAT, Recipe, RecipeError, ScaleReference};
pub use repair::{RepairOptions, RepairReport};
pub use samples::{ByteLength, ElementCount, F16Bits, SampleType, Samples};
pub use topology::Health;
pub use transform::{Axis, SourceUnits, SourceUpAxis};

use soup::Soup;

/// A long tool's question to its caller, asked between steps: return `true` to stop.
pub type Stop<'a> = &'a dyn Fn() -> bool;

/// A long tool stopped because its [`Stop`] said so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// An indexed triangle mesh.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Mesh {
    /// Millimeters, Z up.
    pub positions: Vec<[f32; 3]>,
    /// Indices into `positions`, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

/// An axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bounds {
    /// The lowest X, Y and Z.
    pub min: [f32; 3],
    /// The highest X, Y and Z.
    pub max: [f32; 3],
}

impl Bounds {
    /// Width, depth and height.
    pub fn size(&self) -> [f32; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }

    /// The box around both.
    pub fn union(&self, other: &Bounds) -> Bounds {
        Bounds {
            min: [
                self.min[0].min(other.min[0]),
                self.min[1].min(other.min[1]),
                self.min[2].min(other.min[2]),
            ],
            max: [
                self.max[0].max(other.max[0]),
                self.max[1].max(other.max[1]),
                self.max[2].max(other.max[2]),
            ],
        }
    }
}

/// A mesh's measures in one pass.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Stats {
    /// Cubic millimeters; negative when the winding is inside out.
    pub volume: f64,
    /// Square millimeters.
    pub area: f64,
    /// `None` for a mesh without positions.
    pub bounds: Option<Bounds>,
    /// Connected pieces.
    pub pieces: usize,
    /// The number of triangles.
    pub triangles: usize,
    /// Whether every edge joins exactly two triangles.
    pub watertight: bool,
}

/// Why flat buffers don't make a mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshError {
    /// The index count isn't a multiple of three.
    IndexCount(usize),
    /// An index points past the last position.
    IndexOutOfRange {
        /// The index.
        index: u32,
        /// How many positions there are.
        positions: usize,
    },
}

impl std::fmt::Display for MeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MeshError::IndexCount(n) => write!(f, "{n} indices is not a whole number of triangles"),
            MeshError::IndexOutOfRange { index, positions } => {
                write!(f, "index {index} is past the last of {positions} positions")
            }
        }
    }
}

impl std::error::Error for MeshError {}

impl Mesh {
    /// A mesh of these positions and triangles, as given.
    pub fn new(positions: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) -> Mesh {
        Mesh {
            positions,
            triangles,
        }
    }

    /// A mesh from flat indices, three per triangle (the readers' and GPU buffers' layout).
    pub fn from_flat(positions: Vec<[f32; 3]>, indices: &[u32]) -> Result<Mesh, MeshError> {
        if !indices.len().is_multiple_of(3) {
            return Err(MeshError::IndexCount(indices.len()));
        }
        if let Some(&index) = indices.iter().find(|&&i| i as usize >= positions.len()) {
            return Err(MeshError::IndexOutOfRange {
                index,
                positions: positions.len(),
            });
        }
        let triangles = indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [t[0], t[1], t[2]])
            .collect();
        Ok(Mesh {
            positions,
            triangles,
        })
    }

    /// Three indices per triangle, for GPU buffers.
    pub fn flat_indices(&self) -> Vec<u32> {
        self.triangles.iter().flatten().copied().collect()
    }

    /// A box from `min` to `max`, 8 positions and 12 triangles, wound outward.
    pub fn axis_box(min: [f32; 3], max: [f32; 3]) -> Mesh {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let positions = vec![
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ];
        // Bottom (-Z), top (+Z), front (-Y), back (+Y), right (+X), left (-X).
        let triangles = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [1, 2, 6],
            [1, 6, 5],
            [3, 0, 4],
            [3, 4, 7],
        ];
        Mesh {
            positions,
            triangles,
        }
    }

    /// Whether it has no triangles.
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// The number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Whether every index points at a position.
    pub fn indices_valid(&self) -> bool {
        let n = self.positions.len();
        self.triangles
            .iter()
            .all(|t| t.iter().all(|&i| (i as usize) < n))
    }

    fn corners(&self, t: &[u32; 3]) -> Option<[[f64; 3]; 3]> {
        let p = |i: u32| {
            self.positions
                .get(i as usize)
                .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64])
        };
        Some([p(t[0])?, p(t[1])?, p(t[2])?])
    }

    /// The box around every position, or `None` without positions.
    pub fn bounds(&self) -> Option<Bounds> {
        let mut points = self.positions.iter();
        let first = *points.next()?;
        Some(points.fold(
            Bounds {
                min: first,
                max: first,
            },
            |b, p| b.union(&Bounds { min: *p, max: *p }),
        ))
    }

    /// The enclosed volume in cubic millimeters: positive when wound outward, negative when
    /// inside out. Only meaningful for a watertight mesh.
    pub fn signed_volume(&self) -> f64 {
        self.triangles
            .iter()
            .filter_map(|t| self.corners(t))
            .map(|[a, b, c]| dot(a, cross(b, c)) / 6.0)
            .sum()
    }

    /// The surface area in square millimeters.
    pub fn surface_area(&self) -> f64 {
        self.triangles
            .iter()
            .filter_map(|t| self.corners(t))
            .map(|[a, b, c]| length(cross(sub(b, a), sub(c, a))) / 2.0)
            .sum()
    }

    /// Connected pieces: triangles joined through shared vertex indices. Weld an unindexed mesh
    /// (an STL's) first with [`Mesh::welded`].
    pub fn piece_count(&self) -> usize {
        let n = self.positions.len();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        let mut used = vec![false; n];
        for t in &self.triangles {
            if t.iter().any(|&i| i as usize >= n) {
                continue;
            }
            for &i in t {
                used[i as usize] = true;
            }
            union(&mut parent, t[0], t[1]);
            union(&mut parent, t[0], t[2]);
        }
        (0..n as u32)
            .filter(|&i| used[i as usize] && find(&mut parent, i) == i)
            .count()
    }

    /// Whether the mesh is closed and manifold: every edge is shared by exactly two triangles,
    /// which run along it in opposite directions. An empty mesh, a degenerate triangle or an
    /// index out of range is not watertight. Edges are compared by index, so two surfaces that
    /// touch at one shared vertex still pass.
    pub fn is_watertight(&self) -> bool {
        if self.triangles.is_empty() || !self.indices_valid() {
            return false;
        }
        let mut edges: Vec<(u32, u32)> = Vec::with_capacity(self.triangles.len() * 3);
        for t in &self.triangles {
            if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
                return false;
            }
            edges.extend([(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
        }
        edges.sort_unstable();
        if edges.windows(2).any(|w| w[0] == w[1]) {
            return false;
        }
        edges
            .iter()
            .all(|&(a, b)| edges.binary_search(&(b, a)).is_ok())
    }

    /// Every measure at once.
    pub fn stats(&self) -> Stats {
        Stats {
            volume: self.signed_volume(),
            area: self.surface_area(),
            bounds: self.bounds(),
            pieces: self.piece_count(),
            triangles: self.triangle_count(),
            watertight: self.is_watertight(),
        }
    }

    /// The same mesh with each triangle's winding reversed.
    pub fn flipped(&self) -> Mesh {
        Mesh {
            positions: self.positions.clone(),
            triangles: self.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect(),
        }
    }

    /// The same mesh moved by `offset`.
    pub fn translated(&self, offset: [f32; 3]) -> Mesh {
        Mesh {
            positions: self
                .positions
                .iter()
                .map(|p| [p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]])
                .collect(),
            triangles: self.triangles.clone(),
        }
    }

    /// Adds `other`'s triangles to this mesh, as separate vertices. An index `other` has out of
    /// range stays out of range (`u32::MAX`), so it never points into this mesh's positions.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len();
        let count = other.positions.len();
        self.positions.extend_from_slice(&other.positions);
        let shift = |i: u32| -> u32 {
            if (i as usize) < count {
                u32::try_from(base + i as usize).unwrap_or(u32::MAX)
            } else {
                u32::MAX
            }
        };
        self.triangles
            .extend(other.triangles.iter().map(|t| t.map(shift)));
    }

    /// The same mesh with exactly equal positions merged into one vertex, unused positions
    /// dropped, and triangles with an index out of range left out.
    pub fn welded(&self) -> Mesh {
        let key = |p: &[f32; 3]| p.map(|c| if c == 0.0 { 0u32 } else { c.to_bits() });
        let mut map: HashMap<[u32; 3], u32> = HashMap::new();
        let mut positions = Vec::new();
        let mut remap = vec![u32::MAX; self.positions.len()];
        let mut triangles = Vec::with_capacity(self.triangles.len());
        for t in &self.triangles {
            if t.iter().any(|&i| i as usize >= self.positions.len()) {
                continue;
            }
            let mut out = [0u32; 3];
            for (k, &i) in t.iter().enumerate() {
                if remap[i as usize] == u32::MAX {
                    let p = self.positions[i as usize];
                    let index = *map.entry(key(&p)).or_insert_with(|| {
                        positions.push(p);
                        (positions.len() - 1) as u32
                    });
                    remap[i as usize] = index;
                }
                out[k] = remap[i as usize];
            }
            triangles.push(out);
        }
        Mesh {
            positions,
            triangles,
        }
    }
}

/// The mesh tools: see the crate's documentation.
impl Mesh {
    /// Edge counts and pieces joined through shared edges: what a slicer needs to know.
    pub fn health(&self) -> Health {
        Soup::from_mesh(self).health()
    }

    /// The same mesh without positions no triangle uses, numbered in the order triangles meet
    /// them.
    pub fn compacted(&self) -> Mesh {
        Soup::from_mesh(self).compacted().to_mesh()
    }

    /// The mesh in millimeters, Z up, from a source in `units`.
    pub fn converted(&self, units: &SourceUnits) -> Mesh {
        Soup::from_mesh(self).converted(units).to_mesh()
    }

    /// Moved so its footprint is centered on the origin and it rests on Z = 0.
    pub fn centered_on_bed(&self) -> Mesh {
        Soup::from_mesh(self).centered_on_bed().to_mesh()
    }

    /// Grown or shrunk by `factor` on every axis, about the center of its footprint at its
    /// base, so it stays where it stands.
    pub fn scaled(&self, factor: f64) -> Mesh {
        Soup::from_mesh(self).scaled(factor).to_mesh()
    }

    /// The uniform factor that makes the bounding box `target_mm` long along `axis`; `None`
    /// when the mesh has no extent there or the target isn't a finite number above 0.
    pub fn scale_factor(&self, target_mm: f64, axis: Axis) -> Option<f64> {
        Soup::from_mesh(self).scale_factor(target_mm, axis)
    }

    /// Vertices within `tolerance` millimeters merged: each joins the first kept vertex it's
    /// near, in the order the positions come. Triangles keep their order; positions no
    /// triangle uses stay. A tolerance that isn't above 0 changes nothing. Compare
    /// [`Mesh::welded`], which merges only equal positions.
    pub fn welded_within(&self, tolerance: f64) -> Mesh {
        match Soup::from_mesh(self).welded(tolerance, &|| false) {
            Ok(soup) => soup.to_mesh(),
            Err(Cancelled) => unreachable!("never asked to stop"),
        }
    }

    /// Welded, cleaned (degenerate and repeated triangles, a third triangle on an edge,
    /// specks), oriented outward and closed, with what changed. Watertight when the holes are
    /// simple loops, which is what photogrammetry leaves.
    pub fn repaired(&self, options: &RepairOptions) -> (Mesh, RepairReport) {
        match self.repaired_until(options, &|| false) {
            Ok(done) => done,
            Err(Cancelled) => unreachable!("never asked to stop"),
        }
    }

    /// [`Mesh::repaired`], stopping once `stop` returns true.
    pub fn repaired_until(
        &self,
        options: &RepairOptions,
        stop: Stop<'_>,
    ) -> Result<(Mesh, RepairReport), Cancelled> {
        let (soup, report) = Soup::from_mesh(self).repaired(options, stop)?;
        Ok((soup.to_mesh(), report))
    }

    /// The part on the normal's side of `plane`, the cut closed with flat caps, so a watertight
    /// mesh stays watertight and gains a flat base. Triangles lying in the plane are replaced
    /// by the cap.
    pub fn cut(&self, plane: &Plane) -> (Mesh, CutReport) {
        match self.cut_until(plane, &|| false) {
            Ok(done) => done,
            Err(Cancelled) => unreachable!("never asked to stop"),
        }
    }

    /// [`Mesh::cut`], stopping once `stop` returns true. Capping a long rim is quadratic in its
    /// corners, so a cut through a scan that wasn't decimated first can take a while.
    pub fn cut_until(&self, plane: &Plane, stop: Stop<'_>) -> Result<(Mesh, CutReport), Cancelled> {
        let (soup, report) = Soup::from_mesh(self).cut(plane, stop)?;
        Ok((soup.to_mesh(), report))
    }

    /// Where to cut for a flat base when the person hasn't said: the lowest flat region. A scan
    /// of something standing on a table ends in a ragged rim or a patch of tabletop at its
    /// foot. Near-horizontal triangles (within about 20°) in the lowest fifth of the height are
    /// summed by area in 0.5 mm bands, and the band with the most area, if it covers 2 % of the
    /// footprint, gives a cut `clearance` above its top (at most a quarter of the way up);
    /// otherwise the cut is `fallback_share` of the height above the bottom. MeshKit's
    /// defaults: 0.2 mm and 0.01.
    pub fn suggested_base(&self, clearance: f64, fallback_share: f64) -> Plane {
        Soup::from_mesh(self).suggested_base(clearance, fallback_share)
    }

    /// Fewer triangles with the shape kept: quadric-error edge collapses, cheapest first,
    /// until `target` remain or no collapse is safe. A collapse that would pinch the surface or
    /// turn a triangle over is refused, so a watertight mesh stays watertight; open rims hold
    /// still. A target under 4, or at least the triangle count, returns the mesh unchanged,
    /// apart from triangles with an index out of range, which are left out as by every tool.
    pub fn decimated(&self, target: usize) -> Mesh {
        match self.decimated_until(target, &|| false) {
            Ok(mesh) => mesh,
            Err(Cancelled) => unreachable!("never asked to stop"),
        }
    }

    /// [`Mesh::decimated`], stopping once `stop` returns true.
    pub fn decimated_until(&self, target: usize, stop: Stop<'_>) -> Result<Mesh, Cancelled> {
        Ok(Soup::from_mesh(self).decimated(target, stop)?.to_mesh())
    }
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        let next = parent[i as usize];
        parent[i as usize] = parent[next as usize];
        i = next;
    }
    i
}

fn union(parent: &mut [u32], a: u32, b: u32) {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra != rb {
        parent[ra.max(rb) as usize] = ra.min(rb);
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
