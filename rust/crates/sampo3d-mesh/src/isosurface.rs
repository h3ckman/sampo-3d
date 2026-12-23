// SPDX-License-Identifier: MPL-2.0
//! Surface extraction: marching cubes over a grid of samples, padded with an empty border so the
//! surface always closes (h3ckman/sampo-3d#72).
//!
//! The case table isn't copied from anywhere: it's built from one rule, applied to each face of
//! a cell on its own. On a face, every crossing edge gets a vertex; the segments that join them
//! cut each inside corner off by itself (two inside corners diagonal on a face stay apart). A
//! face's segments depend only on its own four corners, so the two cells that share it draw the
//! same segments, run in opposite directions. The segments of a cell chain into closed loops, and
//! each loop is fanned into triangles from a corner whose diagonals all cross the cell's inside
//! (or, when none does, around a new vertex at the loop's middle), so no diagonal lies on a face
//! a neighbor shares. So every edge of the result has exactly two triangles, running opposite
//! ways: a closed, consistently oriented surface, counter-clockwise seen from outside.

use std::sync::OnceLock;

use crate::{Cancelled, Mesh, Samples, Stop};

/// Which side of the level is inside the object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside {
    /// Values above the level are inside: a density.
    Greater,
    /// Values below the level are inside: a signed distance.
    Less,
}

/// A grid of samples to extract a surface from: `values[(i · ny + j) · nz + k]` is the sample at
/// `min + (i, j, k) · step`, with `step = (max − min) / (shape − 1)`. The samples are 32-bit or
/// 16-bit floats, read in place; a 16-bit one is widened (exactly) as it's read, so meshing it
/// gives the same mesh as meshing it widened first.
#[derive(Clone, Copy, Debug)]
pub struct IsoGrid<'a> {
    /// The samples, z fastest.
    pub values: Samples<'a>,
    /// Samples along x, y and z; each at least 2.
    pub shape: [usize; 3],
    /// Where sample (0, 0, 0) sits.
    pub min: [f64; 3],
    /// Where the last sample sits.
    pub max: [f64; 3],
    /// The value where the surface is.
    pub level: f32,
    /// Which side of `level` is inside.
    pub inside: Inside,
}

/// Why a grid can't be meshed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IsoGridError {
    /// A side has fewer than 2 samples, or the sizes overflow.
    BadShape([usize; 3]),
    /// The values aren't `shape`'s product long.
    WrongLength {
        /// What the shape needs.
        expected: usize,
        /// What came.
        actual: usize,
    },
    /// `min` and `max` aren't finite with `min < max` on every axis.
    BadBounds,
    /// The level isn't a finite number.
    BadLevel,
}

impl std::fmt::Display for IsoGridError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IsoGridError::BadShape(s) => {
                write!(f, "a grid needs at least 2 samples a side, not {s:?}")
            }
            IsoGridError::WrongLength { expected, actual } => {
                write!(f, "the grid's shape needs {expected} values, not {actual}")
            }
            IsoGridError::BadBounds => {
                write!(f, "the grid's bounds need finite min < max on every axis")
            }
            IsoGridError::BadLevel => write!(f, "the iso level isn't a finite number"),
        }
    }
}

impl std::error::Error for IsoGridError {}

impl IsoGrid<'_> {
    /// Checks the grid can be meshed: at least 2 samples a side, as many values as the shape
    /// needs, finite bounds with min < max, and a finite level. The padded grid's vertices must
    /// fit `u32` indices: at most [`VERTICES_PER_POINT`] per padded sample.
    pub fn check(&self) -> Result<(), IsoGridError> {
        let [nx, ny, nz] = self.shape;
        if nx < 2 || ny < 2 || nz < 2 {
            return Err(IsoGridError::BadShape(self.shape));
        }
        let count = nx
            .checked_mul(ny)
            .and_then(|n| n.checked_mul(nz))
            .ok_or(IsoGridError::BadShape(self.shape))?;
        let padded = self.shape.iter().try_fold(VERTICES_PER_POINT, |n, &side| {
            side.checked_add(2).and_then(|side| n.checked_mul(side))
        });
        if padded.is_none_or(|v| u32::try_from(v).is_err()) {
            return Err(IsoGridError::BadShape(self.shape));
        }
        if self.values.count().0 != count {
            return Err(IsoGridError::WrongLength {
                expected: count,
                actual: self.values.count().0,
            });
        }
        let bounded = (0..3).all(|a| {
            self.min[a].is_finite() && self.max[a].is_finite() && self.min[a] < self.max[a]
        });
        if !bounded {
            return Err(IsoGridError::BadBounds);
        }
        if !self.level.is_finite() {
            return Err(IsoGridError::BadLevel);
        }
        Ok(())
    }
}

/// The most vertices extraction makes per padded sample: one on each of the three edges leaving
/// it, and the middles of at most four loops in the cell it's the low corner of.
pub const VERTICES_PER_POINT: usize = 7;

/// A cell corner: bit 0 is +x, bit 1 +y, bit 2 +z.
fn corner_offset(c: usize) -> [usize; 3] {
    [c & 1, (c >> 1) & 1, (c >> 2) & 1]
}

/// The 12 cell edges, each as (lower corner, axis).
const EDGES: [(usize, usize); 12] = [
    (0, 0),
    (2, 0),
    (4, 0),
    (6, 0),
    (0, 1),
    (1, 1),
    (4, 1),
    (5, 1),
    (0, 2),
    (1, 2),
    (2, 2),
    (3, 2),
];

/// The edge joining two corners that differ in one bit.
fn edge_between(a: usize, b: usize) -> usize {
    let lower = a.min(b);
    let axis = (a ^ b).trailing_zeros() as usize;
    EDGES
        .iter()
        .position(|&e| e == (lower, axis))
        .expect("corners one bit apart share an edge")
}

/// The six faces, corners counter-clockwise seen from outside the cell.
const FACES: [[usize; 4]; 6] = [
    [0, 4, 6, 2],
    [1, 3, 7, 5],
    [0, 1, 5, 4],
    [2, 6, 7, 3],
    [0, 2, 3, 1],
    [4, 5, 7, 6],
];

/// One case's surface inside a cell, as edge numbers, counter-clockwise seen from outside.
#[derive(Debug, Default)]
struct Case {
    /// Triangles between crossing points.
    triangles: Vec<[u8; 3]>,
    /// Loops fanned around a new vertex at their middle, in order.
    centered: Vec<Vec<u8>>,
}

/// The 256 cases, by which corners are inside (bit c for corner c).
fn case_table() -> &'static [Case; 256] {
    static TABLE: OnceLock<[Case; 256]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(case_surface))
}

fn case_surface(case: usize) -> Case {
    let inside = |c: usize| case & (1 << c) != 0;
    // Directed segments, start edge to end edge: walking a face counter-clockwise (seen from
    // outside the cell), each run of inside corners is cut off by a segment from the crossing
    // where the walk goes in to the crossing where it comes out. That leaves the inside corners
    // on the segment's right, so the loops wind clockwise around the inside seen from outside
    // the cell, and the triangles they make face away from the inside.
    let mut next = [usize::MAX; 12];
    for face in FACES {
        let crossing = |k: usize| {
            let (a, b) = (face[k], face[(k + 1) % 4]);
            (inside(a) != inside(b)).then(|| (edge_between(a, b), inside(b)))
        };
        // Start on a corner that's outside, so runs of inside corners don't wrap.
        let Some(first) = (0..4).find(|&k| !inside(face[k])) else {
            continue;
        };
        let mut entry = None;
        for step in 0..4 {
            let k = (first + step) % 4;
            if let Some((edge, entering)) = crossing(k) {
                if entering {
                    entry = Some(edge);
                } else if let Some(start) = entry.take() {
                    next[start] = edge;
                }
            }
        }
    }
    let mut surface = Case::default();
    let mut used = [false; 12];
    for start in 0..12 {
        if next[start] == usize::MAX || used[start] {
            continue;
        }
        let mut ring = Vec::new();
        let mut edge = start;
        while !used[edge] {
            used[edge] = true;
            ring.push(edge as u8);
            edge = next[edge];
        }
        // A fan from a corner whose diagonals all cross the cell's inside; a diagonal along a
        // face would be drawn by the neighbor across it too, giving that edge four triangles.
        // With no such corner, a fan around a new vertex in the loop's middle.
        let n = ring.len();
        let interior = |r: usize| {
            (2..n - 1).all(|w| !share_a_face(ring[r] as usize, ring[(r + w) % n] as usize))
        };
        match (0..n).find(|&r| interior(r)) {
            Some(r) => {
                for w in 1..n - 1 {
                    surface
                        .triangles
                        .push([ring[r], ring[(r + w) % n], ring[(r + w + 1) % n]]);
                }
            }
            None => surface.centered.push(ring),
        }
    }
    surface
}

/// The two faces an edge lies on, each as (axis, side).
fn faces_of(edge: usize) -> [(usize, usize); 2] {
    let (corner, axis) = EDGES[edge];
    let offset = corner_offset(corner);
    let others = [(axis + 1) % 3, (axis + 2) % 3];
    others.map(|a| (a, offset[a]))
}

fn share_a_face(a: usize, b: usize) -> bool {
    let fb = faces_of(b);
    faces_of(a).iter().any(|f| fb.contains(f))
}

/// Sample values with the padding around them: inside is positive.
struct Padded<'a> {
    grid: IsoGrid<'a>,
    step: [f64; 3],
}

impl Padded<'_> {
    /// The signed sample at padded index (i, j, k), each from 0 to n + 1; `None` on the border.
    fn value(&self, p: [usize; 3]) -> Option<f32> {
        let [nx, ny, nz] = self.grid.shape;
        if (0..3).any(|a| p[a] == 0 || p[a] > self.grid.shape[a]) {
            return None;
        }
        let (i, j, k) = (p[0] - 1, p[1] - 1, p[2] - 1);
        debug_assert!(i < nx && j < ny && k < nz);
        let v = self.grid.values.get((i * ny + j) * nz + k);
        Some(match self.grid.inside {
            Inside::Greater => v - self.grid.level,
            Inside::Less => self.grid.level - v,
        })
    }

    fn is_inside(&self, p: [usize; 3]) -> bool {
        // NaN is outside, as is the border and the level itself.
        self.value(p).is_some_and(|v| v > 0.0)
    }

    fn position(&self, p: [usize; 3]) -> [f64; 3] {
        std::array::from_fn(|a| self.grid.min[a] + (p[a] as f64 - 1.0) * self.step[a])
    }

    /// Where the surface crosses the edge from padded point `p` along `axis`.
    fn crossing(&self, p: [usize; 3], axis: usize) -> [f64; 3] {
        let mut q = p;
        q[axis] += 1;
        let t = match (self.value(p), self.value(q)) {
            (Some(a), Some(b)) if a.is_finite() && b.is_finite() && a != b => {
                // Kept off the corners, so distinct edges never share a point.
                (f64::from(a) / (f64::from(a) - f64::from(b))).clamp(1e-3, 1.0 - 1e-3)
            }
            // The border (or an infinite or NaN sample): halfway, so the closing skin sits half
            // a cell out.
            _ => 0.5,
        };
        let mut at = self.position(p);
        at[axis] += t * self.step[axis];
        at
    }
}

impl Mesh {
    /// The surface where `grid` crosses its level, closed: the grid is treated as surrounded by
    /// a border of empty samples, so a shape that reaches the grid's edge is capped half a cell
    /// beyond it. Watertight and oriented outward, with positions in the grid's units.
    pub fn isosurface(grid: &IsoGrid<'_>) -> Result<Mesh, IsoGridError> {
        match Mesh::isosurface_until(grid, &|| false)? {
            Ok(mesh) => Ok(mesh),
            Err(Cancelled) => unreachable!("never asked to stop"),
        }
    }

    /// [`Mesh::isosurface`], asking `stop` once per layer of cells.
    pub fn isosurface_until(
        grid: &IsoGrid<'_>,
        stop: Stop<'_>,
    ) -> Result<Result<Mesh, Cancelled>, IsoGridError> {
        grid.check()?;
        let step: [f64; 3] =
            std::array::from_fn(|a| (grid.max[a] - grid.min[a]) / (grid.shape[a] - 1) as f64);
        let field = Padded { grid: *grid, step };
        Ok(extract(&field, stop))
    }
}

/// Vertex numbers for the edges leaving the points of one x-layer, by (j, k) and axis.
struct EdgeLayer {
    ids: Vec<[u32; 3]>,
    nz: usize,
}

impl EdgeLayer {
    fn new(ny: usize, nz: usize) -> EdgeLayer {
        EdgeLayer {
            ids: vec![[u32::MAX; 3]; ny * nz],
            nz,
        }
    }

    fn slot(&mut self, j: usize, k: usize, axis: usize) -> &mut u32 {
        &mut self.ids[j * self.nz + k][axis]
    }

    fn clear(&mut self) {
        self.ids.fill([u32::MAX; 3]);
    }
}

/// The next vertex's number; [`IsoGrid::check`] bounds the count to fit.
fn vertex_id(positions: &[[f32; 3]]) -> u32 {
    u32::try_from(positions.len()).expect("IsoGrid::check bounds the vertices to u32")
}

fn extract(field: &Padded<'_>, stop: Stop<'_>) -> Result<Mesh, Cancelled> {
    let table = case_table();
    // Padded sizes: n + 2 points, n + 1 cells a side.
    let [px, py, pz] = field.grid.shape.map(|n| n + 2);
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    // Edges leaving the points of x-layer i (this cell layer's low side) and i + 1.
    let mut low = EdgeLayer::new(py, pz);
    let mut high = EdgeLayer::new(py, pz);
    // Inside flags of the two point layers.
    let layer_flags = |i: usize| -> Vec<bool> {
        let mut flags = vec![false; py * pz];
        for j in 0..py {
            for k in 0..pz {
                flags[j * pz + k] = field.is_inside([i, j, k]);
            }
        }
        flags
    };
    let mut flags_low = layer_flags(0);
    for i in 0..px - 1 {
        if stop() {
            return Err(Cancelled);
        }
        let flags_high = layer_flags(i + 1);
        for j in 0..py - 1 {
            for k in 0..pz - 1 {
                let mut case = 0usize;
                for c in 0..8 {
                    let [dx, dy, dz] = corner_offset(c);
                    let flags = if dx == 0 { &flags_low } else { &flags_high };
                    if flags[(j + dy) * pz + k + dz] {
                        case |= 1 << c;
                    }
                }
                if case == 0 || case == 255 {
                    continue;
                }
                let mut vertex = |edge: u8, positions: &mut Vec<[f32; 3]>| -> u32 {
                    let (corner, axis) = EDGES[edge as usize];
                    let [dx, dy, dz] = corner_offset(corner);
                    let layer = if dx == 0 { &mut low } else { &mut high };
                    let slot = layer.slot(j + dy, k + dz, axis);
                    if *slot == u32::MAX {
                        let at = field.crossing([i + dx, j + dy, k + dz], axis);
                        *slot = vertex_id(positions);
                        positions.push(at.map(|v| v as f32));
                    }
                    *slot
                };
                let surface = &table[case];
                for t in &surface.triangles {
                    let corners = t.map(|e| vertex(e, &mut positions));
                    triangles.push(corners);
                }
                for ring in &surface.centered {
                    let ids: Vec<u32> = ring.iter().map(|&e| vertex(e, &mut positions)).collect();
                    let mut sum = [0.0f64; 3];
                    for &id in &ids {
                        for a in 0..3 {
                            sum[a] += f64::from(positions[id as usize][a]);
                        }
                    }
                    let center = vertex_id(&positions);
                    positions.push(sum.map(|v| (v / ids.len() as f64) as f32));
                    for w in 0..ids.len() {
                        triangles.push([center, ids[w], ids[(w + 1) % ids.len()]]);
                    }
                }
            }
        }
        std::mem::swap(&mut low, &mut high);
        high.clear();
        flags_low = flags_high;
    }
    Ok(Mesh::new(positions, triangles))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every case's loops close: each crossing edge of the case appears in its triangles, and
    /// every triangle edge inside the cell is shared by two triangles running opposite ways.
    #[test]
    fn every_case_closes_within_its_cell() {
        for case in 1..255 {
            let surface = case_surface(case);
            assert!(
                !surface.triangles.is_empty() || !surface.centered.is_empty(),
                "case {case} has no surface"
            );
            let crossing: Vec<usize> = (0..12)
                .filter(|&e| {
                    let (c, a) = EDGES[e];
                    let d = c | (1 << a);
                    (case >> c & 1) != (case >> d & 1)
                })
                .collect();
            let mut used: Vec<usize> = (surface.triangles.iter().flatten())
                .chain(surface.centered.iter().flatten())
                .map(|&e| e as usize)
                .collect();
            used.sort_unstable();
            used.dedup();
            assert_eq!(used, crossing, "case {case}");
        }
        for case in [0, 255] {
            let surface = case_surface(case);
            assert!(surface.triangles.is_empty() && surface.centered.is_empty());
        }
    }

    /// One inside corner: one triangle facing away from it.
    #[test]
    fn a_corner_faces_away_from_the_inside() {
        let tris = case_surface(1).triangles;
        assert_eq!(tris.len(), 1);
        let mid = |e: u8| {
            let (c, a) = EDGES[e as usize];
            let mut p = corner_offset(c).map(|v| v as f64);
            p[a] += 0.5;
            p
        };
        let [a, b, c] = tris[0].map(mid);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        assert!(
            n.iter().all(|&x| x > 0.0),
            "normal {n:?} should point away from corner 0"
        );
    }
}
