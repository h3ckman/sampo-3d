// SPDX-License-Identifier: MPL-2.0
//! The plane cut for a flat base, and where to put it.

use std::collections::{BTreeMap, HashMap};

use crate::soup::{
    STOP_EVERY, Soup, V3, add, degenerate, div, dot, edges, key, mul, normalized, sub,
};
use crate::topology::chain_loops;
use crate::triangulate::{Corner, basis, contains, signed_area, triangulate};
use crate::{Cancelled, Stop};

/// A plane through `point`; `normal` points to the side a cut keeps. Millimeters, Z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    point: [f64; 3],
    normal: [f64; 3],
}

impl Plane {
    /// The plane through `point` facing `normal`, made unit length. `None` when the normal is
    /// zero or either isn't finite.
    pub fn new(point: [f64; 3], normal: [f64; 3]) -> Option<Plane> {
        let unit = normalized(normal);
        if point.iter().chain(&unit).all(|c| c.is_finite()) && unit != [0.0; 3] {
            Some(Plane {
                point,
                normal: unit,
            })
        } else {
            None
        }
    }

    /// The horizontal plane at height `z`, keeping what's above.
    pub fn horizontal(z: f64) -> Plane {
        Plane {
            point: [0.0, 0.0, z],
            normal: [0.0, 0.0, 1.0],
        }
    }

    /// A point on the plane.
    pub fn point(&self) -> [f64; 3] {
        self.point
    }

    /// The unit normal, towards the kept side.
    pub fn normal(&self) -> [f64; 3] {
        self.normal
    }

    fn distance(&self, p: V3) -> f64 {
        dot(sub(p, self.point), self.normal)
    }
}

#[cfg(feature = "serde")]
mod plane_serde {
    use super::Plane;

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Raw {
        point: [f64; 3],
        normal: [f64; 3],
    }

    impl serde::Serialize for Plane {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            Raw {
                point: self.point,
                normal: self.normal,
            }
            .serialize(s)
        }
    }

    impl<'de> serde::Deserialize<'de> for Plane {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Plane, D::Error> {
            let raw = Raw::deserialize(d)?;
            Plane::new(raw.point, raw.normal).ok_or_else(|| {
                serde::de::Error::custom(
                    "a plane needs a finite point and a normal that isn't zero",
                )
            })
        }
    }
}

/// What a plane cut did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CutReport {
    /// Closed loops where the plane met the surface, each capped flat.
    pub capped_loops: usize,
    /// 1 when some of the rim didn't close into loops (the surface had a hole at the plane),
    /// else 0; a repair afterwards closes it.
    pub open_loops: usize,
    /// The caps' area, in square millimeters.
    pub cap_area: f64,
}

impl Soup {
    /// Keeps the part on the normal's side of `plane` and closes the cut with flat caps, so a
    /// watertight mesh stays watertight and gains a flat face on the plane. Faces lying in the
    /// plane are replaced by the cap.
    pub(crate) fn cut(
        &self,
        plane: &Plane,
        stop: Stop<'_>,
    ) -> Result<(Soup, CutReport), Cancelled> {
        let scale = self.bounds().diagonal().max(1.0);
        let epsilon = scale * 1e-9;
        let mut positions = self.positions.clone();
        let mut distance: Vec<f64> = positions
            .iter()
            .map(|&p| {
                let d = plane.distance(p);
                if d.abs() < epsilon { 0.0 } else { d }
            })
            .collect();
        let mut crossings: HashMap<(usize, usize), usize> = HashMap::new();
        let mut kept = Vec::with_capacity(self.faces.len());
        for (n, &f) in self.faces.iter().enumerate() {
            if n % STOP_EVERY == 0 && stop() {
                return Err(Cancelled);
            }
            let d = f.map(|i| distance[i]);
            if d.iter().all(|&x| x >= 0.0) {
                if d.iter().all(|&x| x == 0.0) {
                    continue;
                }
                kept.push(f);
                continue;
            }
            if d.iter().all(|&x| x <= 0.0) {
                continue;
            }
            // Clip the triangle to the kept side, corner by corner.
            let mut polygon = Vec::with_capacity(4);
            for k in 0..3 {
                let (i, j) = (f[k], f[(k + 1) % 3]);
                let (di, dj) = (distance[i], distance[j]);
                if di >= 0.0 {
                    polygon.push(i);
                }
                if (di > 0.0 && dj < 0.0) || (di < 0.0 && dj > 0.0) {
                    let index = *crossings.entry(key(i, j)).or_insert_with(|| {
                        let t = distance[i] / (distance[i] - distance[j]);
                        let p = add(positions[i], mul(sub(positions[j], positions[i]), t));
                        positions.push(p);
                        distance.push(0.0);
                        positions.len() - 1
                    });
                    polygon.push(index);
                }
            }
            for k in 1..polygon.len().saturating_sub(1) {
                let face = [polygon[0], polygon[k], polygon[k + 1]];
                if !degenerate(face) {
                    kept.push(face);
                }
            }
        }
        let on_plane = |i: usize| distance[i] == 0.0;

        // Rims on the plane: edges used once whose ends both lie in it. The cap runs each the
        // other way.
        let mut count: HashMap<(usize, usize), usize> = HashMap::new();
        for &f in &kept {
            for (u, v) in edges(f) {
                *count.entry(key(u, v)).or_default() += 1;
            }
        }
        let mut links: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut rim_edges = 0;
        for &f in &kept {
            for (u, v) in edges(f) {
                if count[&key(u, v)] == 1 && on_plane(u) && on_plane(v) {
                    links.entry(v).or_default().push(u);
                    rim_edges += 1;
                }
            }
        }
        let loops = chain_loops(links);
        let closed_edges: usize = loops.iter().map(Vec::len).sum();

        // Cap in the plane's own coordinates. Seen from the kept side down the normal, the cap
        // faces away (−normal), so project with the normal reversed.
        let (u, v) = basis(mul(plane.normal, -1.0));
        let flat: Vec<Vec<Corner>> = loops
            .iter()
            .map(|chain| {
                chain
                    .iter()
                    .map(|&id| Corner {
                        id,
                        p: [dot(positions[id], u), dot(positions[id], v)],
                    })
                    .collect()
            })
            .collect();
        let points = |c: &[Corner]| c.iter().map(|c| c.p).collect::<Vec<_>>();
        let outlines: Vec<Vec<[f64; 2]>> = flat.iter().map(|l| points(l)).collect();
        let depth: Vec<usize> = (0..flat.len())
            .map(|i| {
                (0..flat.len())
                    .filter(|&j| i != j && contains(&outlines[j], flat[i][0].p))
                    .count()
            })
            .collect();
        let mut faces = kept;
        let mut cap_area = 0.0;
        for i in 0..flat.len() {
            if stop() {
                return Err(Cancelled);
            }
            if !depth[i].is_multiple_of(2) {
                continue;
            }
            let outline: Vec<Corner> = if signed_area(&outlines[i]) >= 0.0 {
                flat[i].clone()
            } else {
                flat[i].iter().rev().copied().collect()
            };
            let holes: Vec<Vec<Corner>> = (0..flat.len())
                .filter(|&j| depth[j] == depth[i] + 1 && contains(&outlines[i], flat[j][0].p))
                .map(|j| {
                    if signed_area(&outlines[j]) <= 0.0 {
                        flat[j].clone()
                    } else {
                        flat[j].iter().rev().copied().collect()
                    }
                })
                .collect();
            cap_area += signed_area(&points(&outline)).abs() / 2.0;
            for hole in &holes {
                cap_area -= signed_area(&points(hole)).abs() / 2.0;
            }
            faces.extend(triangulate(&outline, &holes, stop)?);
        }
        let report = CutReport {
            capped_loops: loops.len(),
            open_loops: usize::from(closed_edges < rim_edges),
            cap_area,
        };
        Ok((Soup { positions, faces }.compacted(), report))
    }

    /// Where to cut for a flat base: the lowest flat region, as in [`crate::Mesh::suggested_base`].
    pub(crate) fn suggested_base(&self, clearance: f64, fallback_share: f64) -> Plane {
        let b = self.bounds();
        if b.is_empty() {
            return Plane::horizontal(0.0);
        }
        let height = b.size()[2];
        let band = 0.5;
        let limit = b.min[2] + height * 0.2;
        let mut area_by_band: BTreeMap<i64, f64> = BTreeMap::new();
        for &f in &self.faces {
            let (p, q, r) = self.corners(f);
            let center = div(add(add(p, q), r), 3.0);
            if center[2] > limit {
                continue;
            }
            // Within about 20° of flat.
            if self.normal(f)[2].abs() <= 0.94 {
                continue;
            }
            let index = ((center[2] - b.min[2]) / band).floor() as i64;
            *area_by_band.entry(index).or_default() += self.area(f);
        }
        let footprint = b.size()[0] * b.size()[1];
        // The most area; on a tie, the lower band.
        let best = area_by_band
            .iter()
            .fold(None::<(i64, f64)>, |best, (&k, &a)| match best {
                Some((_, ba)) if a <= ba => best,
                _ => Some((k, a)),
            });
        if let Some((index, area)) = best
            && area >= footprint * 0.02
        {
            let z = b.min[2] + (index as f64 + 1.0) * band + clearance;
            return Plane::horizontal(z.min(b.min[2] + height * 0.25));
        }
        Plane::horizontal(b.min[2] + height * fallback_share)
    }
}
