// SPDX-License-Identifier: MPL-2.0
//! Fixture meshes built in code, as forge-ios MeshKit's tests build them (`Fixtures.swift`),
//! so the same cases run on the core.
#![allow(dead_code)]

use sampo3d_mesh::Mesh;

pub type V = [f64; 3];

fn mesh(positions: Vec<V>, triangles: Vec<[u32; 3]>) -> Mesh {
    Mesh::new(
        positions.into_iter().map(|p| p.map(|c| c as f32)).collect(),
        triangles,
    )
}

/// A box from `min` to `max`, outward faces, eight shared corners.
pub fn cube(min: V, max: V) -> Mesh {
    let p = vec![
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], min[1], max[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ];
    let f = vec![
        [0, 2, 1],
        [0, 3, 2], // bottom
        [4, 5, 6],
        [4, 6, 7], // top
        [0, 1, 5],
        [0, 5, 4], // front
        [1, 2, 6],
        [1, 6, 5], // right
        [2, 3, 7],
        [2, 7, 6], // back
        [3, 0, 4],
        [3, 4, 7], // left
    ];
    mesh(p, f)
}

/// The 10 mm box at the origin.
pub fn ten() -> Mesh {
    cube([0.0; 3], [10.0; 3])
}

/// Every triangle owning its own corners, as a textured scan's seams leave it.
pub fn split(m: &Mesh) -> Mesh {
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    for t in &m.triangles {
        let base = positions.len() as u32;
        for &i in t {
            positions.push(m.positions[i as usize]);
        }
        triangles.push([base, base + 1, base + 2]);
    }
    Mesh::new(positions, triangles)
}

/// A UV sphere, outward faces, closed.
pub fn sphere(radius: f64, center: V, rings: usize, segments: usize) -> Mesh {
    let pi = std::f64::consts::PI;
    let mut p = vec![[center[0], center[1], center[2] + radius]];
    for i in 1..rings {
        let theta = pi * i as f64 / rings as f64;
        for j in 0..segments {
            let phi = 2.0 * pi * j as f64 / segments as f64;
            p.push([
                center[0] + radius * theta.sin() * phi.cos(),
                center[1] + radius * theta.sin() * phi.sin(),
                center[2] + radius * theta.cos(),
            ]);
        }
    }
    p.push([center[0], center[1], center[2] - radius]);
    let south = (p.len() - 1) as u32;
    let ring = |i: usize, j: usize| (1 + (i - 1) * segments + (j % segments)) as u32;
    let mut f = Vec::new();
    for j in 0..segments {
        f.push([0, ring(1, j), ring(1, j + 1)]);
    }
    for i in 1..rings - 1 {
        for j in 0..segments {
            let (a, b, c, d) = (
                ring(i, j),
                ring(i + 1, j),
                ring(i + 1, j + 1),
                ring(i, j + 1),
            );
            f.push([a, b, c]);
            f.push([a, c, d]);
        }
    }
    for j in 0..segments {
        f.push([south, ring(rings - 1, j + 1), ring(rings - 1, j)]);
    }
    mesh(p, f)
}

/// MeshKit's default sphere: radius 10 at the origin, 24 rings, 48 segments.
pub fn ball(radius: f64) -> Mesh {
    sphere(radius, [0.0; 3], 24, 48)
}

/// A closed tube (an annulus extruded along Z): cut across, it leaves a ring-shaped cap.
pub fn tube(inner: f64, outer: f64, height: f64, segments: usize) -> Mesh {
    let pi = std::f64::consts::PI;
    let mut p = Vec::new();
    for z in [0.0, height] {
        for r in [outer, inner] {
            for j in 0..segments {
                let a = 2.0 * pi * j as f64 / segments as f64;
                p.push([r * a.cos(), r * a.sin(), z]);
            }
        }
    }
    let v = |top: usize, inner: usize, j: usize| {
        (top * 2 * segments + inner * segments + (j % segments)) as u32
    };
    let mut f = Vec::new();
    for j in 0..segments {
        // Outer wall (faces out), inner wall (faces in toward the axis).
        f.push([v(0, 0, j), v(0, 0, j + 1), v(1, 0, j + 1)]);
        f.push([v(0, 0, j), v(1, 0, j + 1), v(1, 0, j)]);
        f.push([v(0, 1, j), v(1, 1, j + 1), v(0, 1, j + 1)]);
        f.push([v(0, 1, j), v(1, 1, j), v(1, 1, j + 1)]);
        // Top (faces up) and bottom (faces down) rings.
        f.push([v(1, 0, j), v(1, 0, j + 1), v(1, 1, j + 1)]);
        f.push([v(1, 0, j), v(1, 1, j + 1), v(1, 1, j)]);
        f.push([v(0, 0, j), v(0, 1, j + 1), v(0, 0, j + 1)]);
        f.push([v(0, 0, j), v(0, 1, j), v(0, 1, j + 1)]);
    }
    mesh(p, f)
}

/// `m` without the triangles whose centers satisfy `drop`: a hole.
pub fn punching(m: &Mesh, drop: impl Fn(V) -> bool) -> Mesh {
    let triangles = m
        .triangles
        .iter()
        .copied()
        .filter(|t| {
            let mut c = [0.0; 3];
            for &i in t {
                for k in 0..3 {
                    c[k] += f64::from(m.positions[i as usize][k]) / 3.0;
                }
            }
            !drop(c)
        })
        .collect();
    Mesh::new(m.positions.clone(), triangles)
}

/// Each position through `f`.
pub fn mapped(m: &Mesh, f: impl Fn(V) -> V) -> Mesh {
    Mesh::new(
        m.positions
            .iter()
            .map(|p| f(p.map(f64::from)).map(|c| c as f32))
            .collect(),
        m.triangles.clone(),
    )
}

/// Two meshes as one, the second's corners after the first's.
pub fn merged(a: &Mesh, b: &Mesh) -> Mesh {
    let mut m = a.clone();
    m.append(b);
    m
}

/// The bounds in `f64`: min and max.
pub fn bounds(m: &Mesh) -> (V, V) {
    let b = m.bounds().expect("positions");
    (b.min.map(f64::from), b.max.map(f64::from))
}

pub fn size(m: &Mesh) -> V {
    let (lo, hi) = bounds(m);
    [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
}

pub fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// Within the conformance vectors' volume tolerance, 0.1 %.
pub fn near_volume(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3 * b.abs()
}

/// Within the vectors' bounds tolerance, 1 µm.
pub const UM: f64 = 1e-3;
