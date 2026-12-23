// SPDX-License-Identifier: MPL-2.0
//! Vertex clustering, for [`crate::ReadOptions::target_triangles`]: every corner moves to the
//! average of the corners in its cell of a grid over the part, and triangles that collapse are
//! dropped. Coarse but fast and shape-keeping, and it needs only the triangles one at a time,
//! so a file can be reduced as it streams: one pass for the bounds, then one a try, with
//! fewer cells each time until the result fits.
use std::collections::HashMap;

use crate::stl::Triangle;
use crate::{Mesh, Part, Result};

/// Reduces the triangles `visit` gives to at most about `target`. `visit` calls its argument
/// with every triangle, and is called once for the bounds and once a try.
pub(crate) fn stream(
    target: u64,
    mut visit: impl FnMut(&mut dyn FnMut(Triangle)) -> Result<()>,
) -> Result<Part> {
    let mut bounds: Option<([f32; 3], [f32; 3])> = None;
    visit(&mut |t| {
        for p in t {
            let (lo, hi) = bounds.get_or_insert((p, p));
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    })?;
    let Some(bounds) = bounds else {
        return Ok(Part::default());
    };
    let mut resolution = first_resolution(target);
    loop {
        let mut clusters = Clusters::new(bounds, resolution, target);
        visit(&mut |t| clusters.add(t))?;
        let got = clusters.triangle_count();
        if got <= target || resolution == 1 {
            return Ok(clusters.into_part());
        }
        resolution = next_resolution(resolution, got, target);
    }
}

/// Reduces a mesh read whole: each part over its share of `target`, by its triangles. A part
/// within its share stays as it is.
pub(crate) fn mesh(mut mesh: Mesh, target: u64) -> Mesh {
    let total = mesh.triangle_count() as u64;
    if total <= target {
        return mesh;
    }
    for part in &mut mesh.parts {
        let count = part.triangle_count() as u64;
        let share = (u128::from(target) * u128::from(count) / u128::from(total)).max(1) as u64;
        if count <= share {
            continue;
        }
        let positions = &part.positions;
        let reduced = stream(share, |visit| {
            for t in part.indices.as_chunks::<3>().0 {
                if let [Some(a), Some(b), Some(c)] = t.map(|i| positions.get(i as usize)) {
                    visit([*a, *b, *c]);
                }
            }
            Ok(())
        })
        .expect("visiting a part in memory can't fail");
        *part = Part {
            name: part.name.take(),
            color: part.color,
            build_item: part.build_item,
            ..reduced
        };
    }
    mesh.reduced_from = Some(total);
    mesh
}

/// Cells along the longest side for the first try: a closed surface through an n³ grid leaves
/// roughly 6 n² triangles.
fn first_resolution(target: u64) -> u32 {
    ((target as f64 / 6.0).sqrt() as u32).clamp(1, 2_000)
}

/// Fewer cells after a try that gave `got` triangles, scaled by the square root of the
/// overshoot with a little to spare, and always at least one fewer.
fn next_resolution(resolution: u32, got: u64, target: u64) -> u32 {
    let shrink = (target as f64 / got.max(1) as f64).sqrt() * 0.95;
    ((resolution as f64 * shrink) as u32).clamp(1, resolution - 1)
}

/// Bits for each cell coordinate in a key.
const KEY_BITS: u32 = 21;

struct Clusters {
    origin: [f32; 3],
    cell: f32,
    cells: [u32; 3],
    index: HashMap<u64, u32>,
    sums: Vec<[f64; 3]>,
    counts: Vec<u32>,
    indices: Vec<u32>,
}

impl Clusters {
    fn new((lo, hi): ([f32; 3], [f32; 3]), resolution: u32, target: u64) -> Clusters {
        let size = [0, 1, 2].map(|k| (hi[k] - lo[k]).max(1e-6));
        let cell = size[0].max(size[1]).max(size[2]) / resolution as f32;
        let cells = size.map(|s| ((s / cell).ceil() as u32 + 1).min((1 << KEY_BITS) - 1));
        let expected = usize::try_from(target.min(1 << 20)).unwrap_or(1 << 20);
        Clusters {
            origin: lo,
            cell,
            cells,
            index: HashMap::with_capacity(expected / 2),
            sums: Vec::with_capacity(expected / 2),
            counts: Vec::with_capacity(expected / 2),
            indices: Vec::with_capacity(expected * 3),
        }
    }

    fn triangle_count(&self) -> u64 {
        (self.indices.len() / 3) as u64
    }

    fn cluster(&mut self, p: [f32; 3]) -> u32 {
        let c = [0, 1, 2].map(|k| {
            let at = ((p[k] - self.origin[k]) / self.cell).floor();
            (at.max(0.0) as u32).min(self.cells[k] - 1)
        });
        let key = u64::from(c[0]) | u64::from(c[1]) << KEY_BITS | u64::from(c[2]) << (2 * KEY_BITS);
        let point = p.map(f64::from);
        if let Some(&i) = self.index.get(&key) {
            let sum = &mut self.sums[i as usize];
            for k in 0..3 {
                sum[k] += point[k];
            }
            self.counts[i as usize] += 1;
            return i;
        }
        let i = self.sums.len() as u32;
        self.index.insert(key, i);
        self.sums.push(point);
        self.counts.push(1);
        i
    }

    fn add(&mut self, [a, b, c]: Triangle) {
        let (i, j, k) = (self.cluster(a), self.cluster(b), self.cluster(c));
        if i != j && j != k && i != k {
            self.indices.extend_from_slice(&[i, j, k]);
        }
    }

    fn into_part(self) -> Part {
        let positions = self
            .sums
            .iter()
            .zip(&self.counts)
            .map(|(sum, &n)| sum.map(|v| (v / f64::from(n)) as f32))
            .collect();
        Part {
            positions,
            indices: self.indices,
            ..Part::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolutions_always_shrink_and_stop_at_one() {
        assert_eq!(first_resolution(150_000), 158);
        assert_eq!(first_resolution(0), 1);
        assert_eq!(next_resolution(10, 1_000_000, 10), 1);
        assert_eq!(next_resolution(100, 101, 100), 94);
        assert_eq!(next_resolution(2, 3, 2), 1);
    }

    #[test]
    fn a_part_within_its_share_stays_as_it_is() {
        let small = Part {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: Some(vec![[0.0, 0.0, 1.0]; 3]),
            indices: vec![0, 1, 2],
            ..Part::default()
        };
        let mesh = Mesh {
            parts: vec![small.clone()],
            source_unit: crate::Unit::Millimeters,
            format: crate::Format::Obj,
            reduced_from: None,
        };
        let same = super::mesh(mesh, 10);
        assert_eq!(same.parts, vec![small]);
        assert_eq!(same.reduced_from, None);
    }
}
