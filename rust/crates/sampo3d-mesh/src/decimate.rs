// SPDX-License-Identifier: MPL-2.0
//! Decimation by quadric-error edge collapses (Garland and Heckbert 1997).

use std::cmp::Ordering;
use std::collections::{BTreeSet, BinaryHeap};
use std::ops::Add;

use crate::soup::{STOP_EVERY, Soup, V3, add, cross, div, dot, length, normalized, sub};
use crate::{Cancelled, Stop};

/// A symmetric 4×4 error quadric: the sum of squared distances to a set of planes.
#[derive(Clone, Copy, Debug, Default)]
struct Quadric {
    a11: f64,
    a12: f64,
    a13: f64,
    a14: f64,
    a22: f64,
    a23: f64,
    a24: f64,
    a33: f64,
    a34: f64,
    a44: f64,
}

impl Quadric {
    /// The plane n·p + d = 0, weighted.
    fn plane(n: V3, d: f64, w: f64) -> Quadric {
        Quadric {
            a11: w * n[0] * n[0],
            a12: w * n[0] * n[1],
            a13: w * n[0] * n[2],
            a14: w * n[0] * d,
            a22: w * n[1] * n[1],
            a23: w * n[1] * n[2],
            a24: w * n[1] * d,
            a33: w * n[2] * n[2],
            a34: w * n[2] * d,
            a44: w * d * d,
        }
    }

    fn error(&self, p: V3) -> f64 {
        let [x, y, z] = p;
        self.a11 * x * x
            + 2.0 * self.a12 * x * y
            + 2.0 * self.a13 * x * z
            + 2.0 * self.a14 * x
            + self.a22 * y * y
            + 2.0 * self.a23 * y * z
            + 2.0 * self.a24 * y
            + self.a33 * z * z
            + 2.0 * self.a34 * z
            + self.a44
    }

    /// The point of least error, if the quadric pins one down (Cramer's rule).
    fn minimizer(&self) -> Option<V3> {
        let q = self;
        let det = q.a11 * (q.a22 * q.a33 - q.a23 * q.a23) - q.a12 * (q.a12 * q.a33 - q.a23 * q.a13)
            + q.a13 * (q.a12 * q.a23 - q.a22 * q.a13);
        if det.abs() <= 1e-12 {
            return None;
        }
        let (b1, b2, b3) = (-q.a14, -q.a24, -q.a34);
        let x = (b1 * (q.a22 * q.a33 - q.a23 * q.a23) - q.a12 * (b2 * q.a33 - q.a23 * b3)
            + q.a13 * (b2 * q.a23 - q.a22 * b3))
            / det;
        let y = (q.a11 * (b2 * q.a33 - q.a23 * b3) - b1 * (q.a12 * q.a33 - q.a23 * q.a13)
            + q.a13 * (q.a12 * b3 - b2 * q.a13))
            / det;
        let z = (q.a11 * (q.a22 * b3 - b2 * q.a23) - q.a12 * (q.a12 * b3 - b2 * q.a13)
            + b1 * (q.a12 * q.a23 - q.a22 * q.a13))
            / det;
        let p = [x, y, z];
        p.iter().all(|c| c.is_finite()).then_some(p)
    }
}

impl Add for Quadric {
    type Output = Quadric;

    fn add(self, r: Quadric) -> Quadric {
        Quadric {
            a11: self.a11 + r.a11,
            a12: self.a12 + r.a12,
            a13: self.a13 + r.a13,
            a14: self.a14 + r.a14,
            a22: self.a22 + r.a22,
            a23: self.a23 + r.a23,
            a24: self.a24 + r.a24,
            a33: self.a33 + r.a33,
            a34: self.a34 + r.a34,
            a44: self.a44 + r.a44,
        }
    }
}

/// A collapse of edge (u, v) to `position`, valid while both ends keep their versions.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    cost: f64,
    u: usize,
    v: usize,
    version_u: u64,
    version_v: u64,
    position: V3,
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Candidate {}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Candidate {
    /// Reversed, so the max-heap pops the cheapest; ties break on the vertex numbers, so the
    /// same mesh always decimates the same way and a recipe replays exactly.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| (other.u, other.v).cmp(&(self.u, self.v)))
    }
}

impl Soup {
    /// Fewer triangles, the shape kept: quadric-error edge collapses, cheapest first, until
    /// `target` remain or no collapse is safe. A collapse is refused when it would pinch the
    /// surface (the ends share neighbors other than across their faces) or turn a face over,
    /// so a watertight mesh stays watertight. Open rims are held by steep planes along them.
    /// A target under 4, or at least the triangle count, leaves the mesh as it is.
    pub(crate) fn decimated(&self, target: usize, stop: Stop<'_>) -> Result<Soup, Cancelled> {
        if target < 4 || self.faces.len() <= target {
            return Ok(self.clone());
        }
        let mut positions = self.positions.clone();
        let mut faces = self.faces.clone();
        let mut face_alive = vec![true; faces.len()];
        let mut vertex_alive = vec![true; positions.len()];
        let mut version = vec![0u64; positions.len()];
        let mut vertex_faces: Vec<Vec<usize>> = vec![Vec::new(); positions.len()];
        let mut quadrics = vec![Quadric::default(); positions.len()];

        for (i, &f) in faces.iter().enumerate() {
            let av = self.area_vector(f);
            let area = length(av);
            if area.is_nan() || area <= 0.0 {
                continue;
            }
            let n = div(av, area);
            let q = Quadric::plane(n, -dot(n, positions[f[0]]), area / 2.0);
            for v in f {
                quadrics[v] = quadrics[v] + q;
                vertex_faces[v].push(i);
            }
        }
        // Rims: a steep plane through each open edge, perpendicular to its face.
        let edge_map = self.edge_faces();
        let mut keys: Vec<(usize, usize)> = edge_map.keys().copied().collect();
        keys.sort_unstable();
        for &(lo, hi) in &keys {
            let list = &edge_map[&(lo, hi)];
            if list.len() != 1 {
                continue;
            }
            let f = faces[list[0]];
            let (p, q) = (positions[lo], positions[hi]);
            let n = normalized(cross(sub(q, p), self.normal(f)));
            if n == [0.0; 3] {
                continue;
            }
            let pq = sub(q, p);
            let c = Quadric::plane(n, -dot(n, p), 1_000.0 * dot(pq, pq));
            quadrics[lo] = quadrics[lo] + c;
            quadrics[hi] = quadrics[hi] + c;
        }

        let candidate =
            |positions: &[V3], quadrics: &[Quadric], version: &[u64], u: usize, v: usize| {
                let q = quadrics[u] + quadrics[v];
                let mid = div(add(positions[u], positions[v]), 2.0);
                let (mut best, mut best_cost) = (mid, q.error(mid));
                let mut options = vec![positions[u], positions[v]];
                if let Some(p) = q.minimizer()
                    && length(sub(p, mid)) < 4.0 * length(sub(positions[u], positions[v])) + 1e-9
                {
                    options.push(p);
                }
                for p in options {
                    let c = q.error(p);
                    if c < best_cost {
                        best_cost = c;
                        best = p;
                    }
                }
                Candidate {
                    cost: best_cost.max(0.0),
                    u,
                    v,
                    version_u: version[u],
                    version_v: version[v],
                    position: best,
                }
            };
        let live = |vertex_faces: &[Vec<usize>], face_alive: &[bool], v: usize| -> Vec<usize> {
            vertex_faces[v]
                .iter()
                .copied()
                .filter(|&f| face_alive[f])
                .collect()
        };
        let neighbors = |faces: &[[usize; 3]], live_faces: &[usize], v: usize| -> BTreeSet<usize> {
            live_faces
                .iter()
                .flat_map(|&f| faces[f])
                .filter(|&w| w != v)
                .collect()
        };

        let mut heap = BinaryHeap::with_capacity(keys.len());
        for &(lo, hi) in &keys {
            heap.push(candidate(&positions, &quadrics, &version, lo, hi));
        }

        let mut alive = faces.len();
        let mut steps = 0usize;
        while alive > target {
            let Some(c) = heap.pop() else { break };
            steps += 1;
            if steps.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Cancelled);
            }
            let (u, v) = (c.u, c.v);
            if !vertex_alive[u]
                || !vertex_alive[v]
                || version[u] != c.version_u
                || version[v] != c.version_v
            {
                continue;
            }
            let faces_u = live(&vertex_faces, &face_alive, u);
            let faces_v = live(&vertex_faces, &face_alive, v);
            let shared: Vec<usize> = faces_u
                .iter()
                .copied()
                .filter(|&f| faces[f].contains(&v))
                .collect();
            if shared.is_empty() {
                continue;
            }
            // Link condition: the only common neighbors are the far corners of shared faces.
            let common = neighbors(&faces, &faces_u, u)
                .intersection(&neighbors(&faces, &faces_v, v))
                .count();
            if common != shared.len() {
                continue;
            }
            // No face may flip or collapse to a sliver.
            let around: BTreeSet<usize> = faces_u.iter().chain(&faces_v).copied().collect();
            let safe = around.iter().filter(|f| !shared.contains(f)).all(|&f| {
                let before = faces[f];
                let corner = |i: usize| {
                    if i == u || i == v {
                        c.position
                    } else {
                        positions[i]
                    }
                };
                let (p0, p1, p2) = (corner(before[0]), corner(before[1]), corner(before[2]));
                let n_after = cross(sub(p1, p0), sub(p2, p0));
                let (b0, b1, b2) = (
                    positions[before[0]],
                    positions[before[1]],
                    positions[before[2]],
                );
                let n_before = cross(sub(b1, b0), sub(b2, b0));
                dot(n_after, n_before) > 0.2 * length(n_after) * length(n_before)
                    && length(n_after) >= 1e-12
            });
            if !safe {
                continue;
            }

            positions[u] = c.position;
            for &f in &shared {
                face_alive[f] = false;
                alive -= 1;
            }
            for &f in &faces_v {
                if !face_alive[f] {
                    continue;
                }
                for i in faces[f].iter_mut() {
                    if *i == v {
                        *i = u;
                    }
                }
                vertex_faces[u].push(f);
            }
            vertex_alive[v] = false;
            vertex_faces[v].clear();
            vertex_faces[u] = live(&vertex_faces, &face_alive, u);
            quadrics[u] = quadrics[u] + quadrics[v];
            version[u] += 1;
            version[v] += 1;
            let around_u = live(&vertex_faces, &face_alive, u);
            for w in neighbors(&faces, &around_u, u) {
                heap.push(candidate(
                    &positions,
                    &quadrics,
                    &version,
                    u.min(w),
                    u.max(w),
                ));
            }
        }

        let kept: Vec<[usize; 3]> = (0..faces.len())
            .filter(|&i| face_alive[i])
            .map(|i| faces[i])
            .collect();
        Ok(Soup {
            positions,
            faces: kept,
        }
        .compacted())
    }
}
