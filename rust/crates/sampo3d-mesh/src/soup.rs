// SPDX-License-Identifier: MPL-2.0
//! The mesh tools' working copy: `f64` positions and `usize` indices, so a chain of tools (a
//! recipe) rounds to `f32` once, at the end.

use crate::Mesh;

pub(crate) type V3 = [f64; 3];

pub(crate) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// Each component divided by `k`, as MeshKit divides (not times `1 / k`, which rounds
/// differently and changes which of two equal-cost collapses goes first).
pub(crate) fn div(a: V3, k: f64) -> V3 {
    [a[0] / k, a[1] / k, a[2] / k]
}

pub(crate) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// `a` at unit length, or zero for a zero vector.
pub(crate) fn normalized(a: V3) -> V3 {
    let l = length(a);
    if l > 0.0 { div(a, l) } else { [0.0; 3] }
}

/// A face's corners reversed: the other side out.
pub(crate) fn flipped(f: [usize; 3]) -> [usize; 3] {
    [f[0], f[2], f[1]]
}

pub(crate) fn degenerate(f: [usize; 3]) -> bool {
    f[0] == f[1] || f[1] == f[2] || f[2] == f[0]
}

/// The directed edges of a face, in winding order.
pub(crate) fn edges(f: [usize; 3]) -> [(usize, usize); 3] {
    [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])]
}

/// An undirected edge, the smaller index first.
pub(crate) fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// A box in `f64`; empty when `min` is above `max`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Box3 {
    pub min: V3,
    pub max: V3,
}

impl Box3 {
    pub const EMPTY: Box3 = Box3 {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };

    pub fn is_empty(&self) -> bool {
        (0..3).any(|k| self.min[k] > self.max[k])
    }

    pub fn include(&mut self, p: V3) {
        for k in 0..3 {
            self.min[k] = self.min[k].min(p[k]);
            self.max[k] = self.max[k].max(p[k]);
        }
    }

    pub fn size(&self) -> V3 {
        if self.is_empty() {
            [0.0; 3]
        } else {
            sub(self.max, self.min)
        }
    }

    pub fn center(&self) -> V3 {
        mul(add(self.min, self.max), 0.5)
    }

    pub fn diagonal(&self) -> f64 {
        length(self.size())
    }
}

/// Indexed triangles in `f64`. Every index is in range: [`Soup::from_mesh`] leaves out
/// triangles that point past the positions.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Soup {
    pub positions: Vec<V3>,
    pub faces: Vec<[usize; 3]>,
}

impl Soup {
    pub fn from_mesh(mesh: &Mesh) -> Soup {
        let n = mesh.positions.len();
        Soup {
            positions: mesh.positions.iter().map(|p| p.map(f64::from)).collect(),
            faces: mesh
                .triangles
                .iter()
                .filter(|t| t.iter().all(|&i| (i as usize) < n))
                .map(|t| t.map(|i| i as usize))
                .collect(),
        }
    }

    pub fn to_mesh(&self) -> Mesh {
        Mesh {
            positions: self.positions.iter().map(|p| p.map(|c| c as f32)).collect(),
            triangles: self
                .faces
                .iter()
                .map(|f| f.map(|i| u32::try_from(i).unwrap_or(u32::MAX)))
                .collect(),
        }
    }

    pub fn corners(&self, f: [usize; 3]) -> (V3, V3, V3) {
        (
            self.positions[f[0]],
            self.positions[f[1]],
            self.positions[f[2]],
        )
    }

    /// Twice the face's area, along its normal.
    pub fn area_vector(&self, f: [usize; 3]) -> V3 {
        let (p, q, r) = self.corners(f);
        cross(sub(q, p), sub(r, p))
    }

    pub fn normal(&self, f: [usize; 3]) -> V3 {
        normalized(self.area_vector(f))
    }

    pub fn area(&self, f: [usize; 3]) -> f64 {
        length(self.area_vector(f)) / 2.0
    }

    /// The box around the faces' corners (positions no face uses don't count).
    pub fn bounds(&self) -> Box3 {
        let mut b = Box3::EMPTY;
        for &f in &self.faces {
            for i in f {
                b.include(self.positions[i]);
            }
        }
        b
    }

    pub fn mapped(&self, transform: impl Fn(V3) -> V3) -> Soup {
        Soup {
            positions: self.positions.iter().map(|&p| transform(p)).collect(),
            faces: self.faces.clone(),
        }
    }

    /// Drops positions no face uses, numbering the rest in the order faces meet them.
    pub fn compacted(&self) -> Soup {
        let mut remap = vec![usize::MAX; self.positions.len()];
        let mut positions = Vec::with_capacity(self.positions.len());
        let faces = self
            .faces
            .iter()
            .map(|f| {
                f.map(|i| {
                    if remap[i] == usize::MAX {
                        remap[i] = positions.len();
                        positions.push(self.positions[i]);
                    }
                    remap[i]
                })
            })
            .collect();
        Soup { positions, faces }
    }
}

/// How often a long loop asks whether to stop.
pub(crate) const STOP_EVERY: usize = 4096;
