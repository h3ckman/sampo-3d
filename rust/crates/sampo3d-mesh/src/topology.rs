// SPDX-License-Identifier: MPL-2.0
//! Edges, pieces and holes: what a slicer needs to know about a surface.

use std::collections::{BTreeMap, HashMap};

use crate::soup::{Soup, edges, key};

/// What a slicer needs to know about a mesh's surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Health {
    /// Edges used by one face only: the rims of holes.
    pub boundary_edges: usize,
    /// Edges used by three or more faces.
    pub non_manifold_edges: usize,
    /// Edges whose two faces run the same way (one of them is inside out).
    pub misoriented_edges: usize,
    /// Groups of faces joined through shared edges.
    pub components: usize,
}

impl Health {
    /// Closed, manifold and consistently oriented: a solid a slicer can fill.
    pub fn is_watertight(&self) -> bool {
        self.boundary_edges == 0 && self.non_manifold_edges == 0 && self.misoriented_edges == 0
    }
}

impl Soup {
    /// The faces on each undirected edge, in face order.
    pub(crate) fn edge_faces(&self) -> HashMap<(usize, usize), Vec<usize>> {
        let mut map: HashMap<(usize, usize), Vec<usize>> =
            HashMap::with_capacity(self.faces.len() * 2);
        for (i, &f) in self.faces.iter().enumerate() {
            for (u, v) in edges(f) {
                map.entry(key(u, v)).or_default().push(i);
            }
        }
        map
    }

    pub(crate) fn health(&self) -> Health {
        // (runs from the lower index to the higher, runs the other way)
        let mut directed: HashMap<(usize, usize), (usize, usize)> =
            HashMap::with_capacity(self.faces.len() * 2);
        for &f in &self.faces {
            for (u, v) in edges(f) {
                let entry = directed.entry(key(u, v)).or_default();
                if u < v {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        let mut health = Health {
            components: self.components().len(),
            ..Health::default()
        };
        for (forward, backward) in directed.into_values() {
            match forward + backward {
                1 => health.boundary_edges += 1,
                2 => {
                    if forward != 1 {
                        health.misoriented_edges += 1;
                    }
                }
                _ => health.non_manifold_edges += 1,
            }
        }
        health
    }

    /// Groups of faces joined through shared edges, each from its lowest face.
    pub(crate) fn components(&self) -> Vec<Vec<usize>> {
        let edge_faces = self.edge_faces();
        let mut seen = vec![false; self.faces.len()];
        let mut groups = Vec::new();
        for start in 0..self.faces.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut group = Vec::new();
            let mut stack = vec![start];
            while let Some(f) = stack.pop() {
                group.push(f);
                for (u, v) in edges(self.faces[f]) {
                    for &g in edge_faces.get(&key(u, v)).into_iter().flatten() {
                        if !seen[g] {
                            seen[g] = true;
                            stack.push(g);
                        }
                    }
                }
            }
            groups.push(group);
        }
        groups
    }

    /// Closed loops of boundary edges, each in the order a face filling the hole would wind
    /// (the reverse of its neighbors' edges). Chains that don't close are left out.
    pub(crate) fn boundary_loops(&self) -> Vec<Vec<usize>> {
        let mut count: HashMap<(usize, usize), usize> = HashMap::new();
        for &f in &self.faces {
            for (u, v) in edges(f) {
                *count.entry(key(u, v)).or_default() += 1;
            }
        }
        // A face's boundary edge u→v is walked v→u by the fill.
        let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &f in &self.faces {
            for (u, v) in edges(f) {
                if count[&key(u, v)] == 1 {
                    next.entry(v).or_default().push(u);
                }
            }
        }
        chain_loops(next)
    }
}

/// Follows `links` into closed loops of at least three, using each link once, starting from
/// the lowest vertex with links left.
pub(crate) fn chain_loops(links: BTreeMap<usize, Vec<usize>>) -> Vec<Vec<usize>> {
    let limit = links.len() + 1;
    let starts: Vec<usize> = links.keys().copied().collect();
    let mut next: BTreeMap<usize, std::collections::VecDeque<usize>> = links
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect();
    let mut loops = Vec::new();
    for start in starts {
        while let Some(first) = next.get_mut(&start).and_then(|outs| outs.pop_front()) {
            let mut chain = vec![start];
            let mut current = first;
            let mut closed = false;
            while chain.len() <= limit {
                if current == start {
                    closed = true;
                    break;
                }
                chain.push(current);
                let Some(following) = next.get_mut(&current).and_then(|outs| outs.pop_front())
                else {
                    break;
                };
                current = following;
            }
            if closed && chain.len() >= 3 {
                loops.push(chain);
            }
        }
    }
    loops
}
