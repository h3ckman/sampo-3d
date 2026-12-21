// SPDX-License-Identifier: MPL-2.0
//! Repair: weld, clean, orient outward and close a scan.

use std::collections::{HashMap, HashSet};

use crate::soup::{
    STOP_EVERY, Soup, V3, add, cross, degenerate, div, dot, edges, flipped, key, length, sub,
};
use crate::topology::Health;
use crate::triangulate::{Corner, basis, ear_clip, is_simple, newell_normal, signed_area};
use crate::{Cancelled, Stop};

/// How hard to repair. The defaults suit a photogrammetry scan in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct RepairOptions {
    /// Corners closer than this, in millimeters, become one vertex. Scans split vertices along
    /// texture seams; welding them makes the surface one piece.
    pub weld_tolerance: f64,
    /// Pieces with fewer faces than this share of the largest piece's are dropped (floating
    /// specks of background). 0 keeps everything.
    pub minimum_component_share: f64,
    /// Fill every hole, so the mesh closes.
    pub fill_holes: bool,
}

impl Default for RepairOptions {
    fn default() -> Self {
        RepairOptions {
            weld_tolerance: 0.001,
            minimum_component_share: 0.01,
            fill_holes: true,
        }
    }
}

/// What a repair changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RepairReport {
    /// Vertices merged into another.
    pub welded_vertices: usize,
    /// Faces dropped: degenerate, repeated, or a third face on an edge.
    pub removed_faces: usize,
    /// Pieces dropped as specks.
    pub removed_components: usize,
    /// Faces turned to agree with their neighbors.
    pub flipped_faces: usize,
    /// Holes closed.
    pub filled_holes: usize,
    /// Faces added to close them.
    pub added_faces: usize,
    /// The repaired mesh's health.
    pub health: Health,
}

impl Soup {
    /// Welds, cleans, orients outward and closes. Watertight when the holes are simple loops,
    /// which is what Object Capture leaves.
    pub(crate) fn repaired(
        &self,
        options: &RepairOptions,
        stop: Stop<'_>,
    ) -> Result<(Soup, RepairReport), Cancelled> {
        let mut report = RepairReport::default();
        let before = self.positions.len();
        let mut mesh = self.welded(options.weld_tolerance, stop)?;
        report.welded_vertices = before - mesh.positions.len();

        let face_count = mesh.faces.len();
        mesh = mesh
            .without_degenerate_and_duplicate_faces()
            .without_extra_faces_on_edges();
        report.removed_faces = face_count - mesh.faces.len();
        if stop() {
            return Err(Cancelled);
        }

        if options.minimum_component_share > 0.0 {
            let (kept, dropped) = mesh.dropping_small_components(options.minimum_component_share);
            mesh = kept;
            report.removed_components = dropped;
        }

        let (oriented, flips) = mesh.oriented_consistently();
        mesh = oriented;
        report.flipped_faces = flips;
        if stop() {
            return Err(Cancelled);
        }

        if options.fill_holes {
            let (filled, holes, added) = mesh.holes_filled(stop)?;
            mesh = filled;
            report.filled_holes = holes;
            report.added_faces = added;
        }

        mesh = mesh.oriented_outward().compacted();
        report.health = mesh.health();
        Ok((mesh, report))
    }

    /// Merges vertices within `tolerance` of each other, on a grid of `tolerance` cells; the
    /// 27 cells around each point are searched, so points either side of a cell wall merge.
    /// Each point joins the first kept vertex it's near, in the order the positions come.
    pub(crate) fn welded(&self, tolerance: f64, stop: Stop<'_>) -> Result<Soup, Cancelled> {
        if tolerance.is_nan() || tolerance <= 0.0 || self.positions.is_empty() {
            return Ok(self.clone());
        }
        let cell = |p: V3| p.map(|c| (c / tolerance).floor() as i64);
        let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::with_capacity(self.positions.len());
        let mut remap = vec![0usize; self.positions.len()];
        let mut kept: Vec<V3> = Vec::with_capacity(self.positions.len());
        let t2 = tolerance * tolerance;
        for (i, &p) in self.positions.iter().enumerate() {
            if i % STOP_EVERY == 0 && stop() {
                return Err(Cancelled);
            }
            let c = cell(p);
            let mut found = None;
            'search: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        // Saturating: a position far past the tolerance's range sits in an edge cell, never
                        // overflows.
                        let near = [
                            c[0].saturating_add(dx),
                            c[1].saturating_add(dy),
                            c[2].saturating_add(dz),
                        ];
                        for &k in grid.get(&near).into_iter().flatten() {
                            let d = sub(kept[k], p);
                            if dot(d, d) <= t2 {
                                found = Some(k);
                                break 'search;
                            }
                        }
                    }
                }
            }
            remap[i] = match found {
                Some(k) => k,
                None => {
                    grid.entry(c).or_default().push(kept.len());
                    kept.push(p);
                    kept.len() - 1
                }
            };
        }
        Ok(Soup {
            positions: kept,
            faces: self.faces.iter().map(|f| f.map(|i| remap[i])).collect(),
        })
    }

    /// Drops faces with a repeated corner or no area, and second copies of a face.
    fn without_degenerate_and_duplicate_faces(&self) -> Soup {
        let mut seen = HashSet::new();
        let faces = self
            .faces
            .iter()
            .copied()
            .filter(|&f| {
                let area = length(self.area_vector(f));
                if degenerate(f) || area.is_nan() || area <= 0.0 {
                    return false;
                }
                let mut sorted = f;
                sorted.sort_unstable();
                seen.insert(sorted)
            })
            .collect();
        Soup {
            positions: self.positions.clone(),
            faces,
        }
    }

    /// Keeps at most two faces on any edge (the first two met), so the surface is manifold.
    fn without_extra_faces_on_edges(&self) -> Soup {
        let mut count: HashMap<(usize, usize), usize> = HashMap::new();
        let mut faces = Vec::with_capacity(self.faces.len());
        for &f in &self.faces {
            let keys = edges(f).map(|(u, v)| key(u, v));
            if keys.iter().any(|k| count.get(k).copied().unwrap_or(0) >= 2) {
                continue;
            }
            for k in keys {
                *count.entry(k).or_default() += 1;
            }
            faces.push(f);
        }
        Soup {
            positions: self.positions.clone(),
            faces,
        }
    }

    fn dropping_small_components(&self, share: f64) -> (Soup, usize) {
        let groups = self.components();
        let Some(largest) = groups.iter().map(Vec::len).max() else {
            return (self.clone(), 0);
        };
        if groups.len() <= 1 {
            return (self.clone(), 0);
        }
        let minimum = (largest as f64 * share).ceil() as usize;
        let mut keep: Vec<usize> = groups
            .iter()
            .filter(|g| g.len() >= minimum)
            .flatten()
            .copied()
            .collect();
        let dropped = groups.iter().filter(|g| g.len() < minimum).count();
        keep.sort_unstable();
        (
            Soup {
                positions: self.positions.clone(),
                faces: keep.into_iter().map(|i| self.faces[i]).collect(),
            },
            dropped,
        )
    }

    /// Flips faces so neighbors agree: across every shared edge the two faces run opposite
    /// ways. Walks each piece from its lowest face.
    fn oriented_consistently(&self) -> (Soup, usize) {
        let mut faces = self.faces.clone();
        let edge_faces = self.edge_faces();
        let mut visited = vec![false; faces.len()];
        let mut flips = 0;
        for start in 0..faces.len() {
            if visited[start] {
                continue;
            }
            visited[start] = true;
            let mut stack = vec![start];
            while let Some(f) = stack.pop() {
                for (u, v) in edges(faces[f]) {
                    for &g in edge_faces.get(&key(u, v)).into_iter().flatten() {
                        if g == f || visited[g] {
                            continue;
                        }
                        visited[g] = true;
                        // g must run v→u; if it runs u→v it's the wrong way round.
                        if edges(faces[g]).contains(&(u, v)) {
                            faces[g] = flipped(faces[g]);
                            flips += 1;
                        }
                        stack.push(g);
                    }
                }
            }
        }
        (
            Soup {
                positions: self.positions.clone(),
                faces,
            },
            flips,
        )
    }

    /// Turns each piece inside out if its volume is negative, so normals point outward.
    pub(crate) fn oriented_outward(&self) -> Soup {
        let mut faces = self.faces.clone();
        for group in self.components() {
            let v: f64 = group
                .iter()
                .map(|&i| {
                    let (p, q, r) = self.corners(faces[i]);
                    dot(p, cross(q, r))
                })
                .sum();
            if v < 0.0 {
                for &i in &group {
                    faces[i] = flipped(faces[i]);
                }
            }
        }
        Soup {
            positions: self.positions.clone(),
            faces,
        }
    }

    /// Closes every boundary loop: ear clipping in the loop's own best-fit plane when that
    /// projection is a simple polygon, otherwise a fan from a new center vertex.
    fn holes_filled(&self, stop: Stop<'_>) -> Result<(Soup, usize, usize), Cancelled> {
        let mut mesh = self.clone();
        let (mut holes, mut added) = (0, 0);
        for chain in self.boundary_loops() {
            if stop() {
                return Err(Cancelled);
            }
            let points: Vec<V3> = chain.iter().map(|&i| mesh.positions[i]).collect();
            let new_faces: Vec<[usize; 3]> = if chain.len() == 3 {
                vec![[chain[0], chain[1], chain[2]]]
            } else {
                let n = newell_normal(&points);
                let (u, v) = basis(n);
                let flat: Vec<[f64; 2]> = points.iter().map(|&p| [dot(p, u), dot(p, v)]).collect();
                if n != [0.0; 3] && signed_area(&flat) > 0.0 && is_simple(&flat) {
                    let outline: Vec<Corner> = chain
                        .iter()
                        .zip(&flat)
                        .map(|(&id, &p)| Corner { id, p })
                        .collect();
                    ear_clip(&outline, stop)?
                } else {
                    let sum = points.iter().fold([0.0; 3], |s, &p| add(s, p));
                    let center = div(sum, points.len() as f64);
                    let c = mesh.positions.len();
                    mesh.positions.push(center);
                    (0..chain.len())
                        .map(|i| [chain[i], chain[(i + 1) % chain.len()], c])
                        .collect()
                }
            };
            added += new_faces.len();
            mesh.faces.extend(new_faces);
            holes += 1;
        }
        Ok((mesh, holes, added))
    }
}
