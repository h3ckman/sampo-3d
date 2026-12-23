// SPDX-License-Identifier: MPL-2.0
//! The Hausdorff distance between two meshes, sampled at their vertices and their triangles'
//! centroids: the farthest any sample of one lies from the other's surface, either way. Each distance is exact (to the
//! nearest point on the nearest triangle); a uniform grid of triangles finds the candidates.

use sampo3d_mesh::Mesh;

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn add_scaled(a: V, b: V, s: f64) -> V {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
fn widen(p: [f32; 3]) -> V {
    p.map(f64::from)
}

/// The closest point to `p` on triangle `abc` (Ericson, Real-Time Collision Detection, 5.1.5).
fn closest_on_triangle(p: V, a: V, b: V, c: V) -> V {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add_scaled(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add_scaled(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add_scaled(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    add_scaled(add_scaled(a, ab, vb * denom), ac, vc * denom)
}

/// A mesh's triangles binned in a uniform grid, each in every cell its bounding box meets.
struct Grid<'a> {
    mesh: &'a Mesh,
    origin: V,
    cell: f64,
    dims: [i64; 3],
    offsets: Vec<u32>,
    items: Vec<u32>,
}

impl<'a> Grid<'a> {
    fn new(mesh: &'a Mesh) -> Grid<'a> {
        let bounds = mesh.bounds().expect("a mesh with triangles");
        let (min, max) = (widen(bounds.min), widen(bounds.max));
        // About two triangles a cell along the surface: cells the size of two mean edges.
        let n = mesh.triangles.len().min(100_000);
        let mean_edge = mesh.triangles[..n]
            .iter()
            .map(|t| {
                let (a, b) = (
                    widen(mesh.positions[t[0] as usize]),
                    widen(mesh.positions[t[1] as usize]),
                );
                dot(sub(b, a), sub(b, a)).sqrt()
            })
            .sum::<f64>()
            / n as f64;
        let extent = (0..3).map(|a| max[a] - min[a]).fold(0.0, f64::max);
        let cell = (2.0 * mean_edge).max(extent / 1024.0).max(1e-9);
        let dims = [0, 1, 2].map(|a| (((max[a] - min[a]) / cell).floor() as i64 + 1).max(1));
        let mut grid = Grid {
            mesh,
            origin: min,
            cell,
            dims,
            offsets: Vec::new(),
            items: Vec::new(),
        };
        let cells = (dims[0] * dims[1] * dims[2]) as usize;
        let mut counts = vec![0u32; cells + 1];
        let span = |t: &[u32; 3], grid: &Grid<'_>| {
            let ps = t.map(|i| widen(mesh.positions[i as usize]));
            let lo: [i64; 3] =
                [0, 1, 2].map(|a| grid.index(ps.iter().map(|p| p[a]).fold(f64::MAX, f64::min), a));
            let hi: [i64; 3] =
                [0, 1, 2].map(|a| grid.index(ps.iter().map(|p| p[a]).fold(f64::MIN, f64::max), a));
            (lo, hi)
        };
        for t in &mesh.triangles {
            let (lo, hi) = span(t, &grid);
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        counts[grid.flat([x, y, z]) + 1] += 1;
                    }
                }
            }
        }
        for i in 1..counts.len() {
            counts[i] += counts[i - 1];
        }
        let mut fill = counts.clone();
        let mut items = vec![0u32; counts[cells] as usize];
        for (ti, t) in mesh.triangles.iter().enumerate() {
            let (lo, hi) = span(t, &grid);
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        let c = grid.flat([x, y, z]);
                        items[fill[c] as usize] = ti as u32;
                        fill[c] += 1;
                    }
                }
            }
        }
        grid.offsets = counts;
        grid.items = items;
        grid
    }

    fn index(&self, v: f64, axis: usize) -> i64 {
        (((v - self.origin[axis]) / self.cell).floor() as i64).clamp(0, self.dims[axis] - 1)
    }

    fn flat(&self, c: [i64; 3]) -> usize {
        ((c[0] * self.dims[1] + c[1]) * self.dims[2] + c[2]) as usize
    }

    /// The distance from `p` to the nearest point of the mesh.
    fn distance(&self, p: V) -> f64 {
        let start = [0, 1, 2].map(|a| self.index(p[a], a));
        // How far p is outside its starting cell's box.
        let outside: f64 = (0..3)
            .map(|a| {
                let lo = self.origin[a] + start[a] as f64 * self.cell;
                let d = (lo - p[a]).max(p[a] - (lo + self.cell)).max(0.0);
                d * d
            })
            .sum::<f64>()
            .sqrt();
        let mut best = f64::MAX;
        let largest = self.dims.iter().copied().max().unwrap_or(1);
        for r in 0..=largest {
            for x in (start[0] - r).max(0)..=(start[0] + r).min(self.dims[0] - 1) {
                for y in (start[1] - r).max(0)..=(start[1] + r).min(self.dims[1] - 1) {
                    for z in (start[2] - r).max(0)..=(start[2] + r).min(self.dims[2] - 1) {
                        let ring = (x - start[0])
                            .abs()
                            .max((y - start[1]).abs())
                            .max((z - start[2]).abs());
                        if ring != r {
                            continue;
                        }
                        let c = self.flat([x, y, z]);
                        for &ti in
                            &self.items[self.offsets[c] as usize..self.offsets[c + 1] as usize]
                        {
                            let t = self.mesh.triangles[ti as usize]
                                .map(|i| widen(self.mesh.positions[i as usize]));
                            let q = closest_on_triangle(p, t[0], t[1], t[2]);
                            let d = dot(sub(p, q), sub(p, q));
                            if d < best {
                                best = d;
                            }
                        }
                    }
                }
            }
            // Cells beyond ring r are at least r cells from the starting cell.
            let bound = r as f64 * self.cell - outside;
            if best < f64::MAX && best.sqrt() <= bound {
                break;
            }
        }
        best.sqrt()
    }
}

/// Where `mesh` is sampled: every vertex and every triangle's centroid.
fn samples(mesh: &Mesh) -> Vec<V> {
    let mut points: Vec<V> = mesh.positions.iter().map(|&p| widen(p)).collect();
    points.extend(mesh.triangles.iter().map(|t| {
        let [a, b, c] = t.map(|i| widen(mesh.positions[i as usize]));
        [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0)
    }));
    points
}

/// The farthest and the mean distance from `from`'s samples to `to`'s surface, on every core.
fn one_way(from: &Mesh, to: &Mesh) -> (f64, f64) {
    let grid = Grid::new(to);
    let points = samples(from);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = points.len().div_ceil(threads).max(1);
    let parts: Vec<(f64, f64)> = std::thread::scope(|scope| {
        let handles: Vec<_> = points
            .chunks(chunk)
            .map(|points| {
                let grid = &grid;
                scope.spawn(move || {
                    points.iter().fold((0.0f64, 0.0f64), |(far, sum), &p| {
                        let d = grid.distance(p);
                        (far.max(d), sum + d)
                    })
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a distance thread"))
            .collect()
    });
    let far = parts.iter().map(|p| p.0).fold(0.0, f64::max);
    let mean = parts.iter().map(|p| p.1).sum::<f64>() / points.len().max(1) as f64;
    (far, mean)
}

/// How far apart an input and its simplified mesh are, sampled at both meshes' vertices and
/// triangle centroids, in the meshes' units.
#[derive(Clone, Copy, Debug)]
pub struct Distances {
    /// The Hausdorff distance: the larger of the two directions.
    pub hausdorff: f64,
    /// The farthest the input's samples lie from the simplified surface: what simplifying lost.
    pub input_to_simplified: f64,
    /// The farthest the simplified mesh's samples lie from the input's surface. A simplifier
    /// that keeps the input's vertices scores 0 at those, so this direction favors it.
    pub simplified_to_input: f64,
    /// The mean distance from the simplified mesh's samples to the input's surface; biased the
    /// same way.
    pub simplified_to_input_mean: f64,
}

/// The distances between the input `a` and the simplified `b`.
pub fn distance(a: &Mesh, b: &Mesh) -> Distances {
    let (ab, _) = one_way(a, b);
    let (ba, mean) = one_way(b, a);
    Distances {
        hausdorff: ab.max(ba),
        input_to_simplified: ab,
        simplified_to_input: ba,
        simplified_to_input_mean: mean,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_and_a_shifted_box() {
        let a = Mesh::axis_box([0.0; 3], [10.0; 3]);
        let b = Mesh::axis_box([0.5, 0.0, 0.0], [10.5, 10.0, 10.0]);
        let h = distance(&a, &b).hausdorff;
        assert!((h - 0.5).abs() < 1e-9, "{h}");
        assert!(distance(&a, &a).hausdorff < 1e-12);
    }

    #[test]
    fn closest_points() {
        let (a, b, c) = ([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let q = closest_on_triangle([0.2, 0.2, 3.0], a, b, c);
        assert!(
            (0..3).all(|i| (q[i] - [0.2, 0.2, 0.0][i]).abs() < 1e-12),
            "{q:?}"
        );
        assert_eq!(closest_on_triangle([-1.0, -1.0, 0.0], a, b, c), a);
        assert_eq!(closest_on_triangle([2.0, 0.0, 0.0], a, b, c), b);
    }
}
