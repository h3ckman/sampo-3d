// SPDX-License-Identifier: MPL-2.0
//! The trial's inputs: deterministic meshes made in code (the D-54 corpus doesn't exist yet),
//! and photo to 3D's golden 256³ mesh, opt-in.

use std::path::{Path, PathBuf};

use sampo3d_mesh::Mesh;

/// The variable that names the golden TripoSR folder (private data, never in git).
pub const GOLDEN_VARIABLE: &str = "SAMPO3D_GOLDEN_TRIPOSR";

/// A hash of an integer, in −1..1: the same every time.
fn noise(key: u64) -> f64 {
    let mut h = key.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 32;
    (h % 2_000_001) as f64 / 1_000_000.0 - 1.0
}

/// A closed, scan-like blob: an icosahedron subdivided `level` times (20 · 4^level triangles,
/// every vertex joining 5 or 6 of them, as in a scan), pushed onto a sphere of radius 25 mm
/// with low bumps and fine noise. The same bytes every time.
pub fn blob(level: u32) -> Mesh {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut points: Vec<[f64; 3]> = vec![
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ];
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..level {
        let mut middle: std::collections::HashMap<(u32, u32), u32> =
            std::collections::HashMap::with_capacity(triangles.len() * 3 / 2);
        let mut split = |a: u32, b: u32, points: &mut Vec<[f64; 3]>| {
            *middle.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (p, q) = (points[a as usize], points[b as usize]);
                points.push([
                    (p[0] + q[0]) / 2.0,
                    (p[1] + q[1]) / 2.0,
                    (p[2] + q[2]) / 2.0,
                ]);
                (points.len() - 1) as u32
            })
        };
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for [a, b, c] in triangles {
            let (ab, bc, ca) = (
                split(a, b, &mut points),
                split(b, c, &mut points),
                split(c, a, &mut points),
            );
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        triangles = next;
    }
    let positions = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let u = p.map(|c| c / len);
            let (theta, phi) = (u[2].acos(), u[1].atan2(u[0]));
            let r = 25.0
                * (1.0
                    + 0.08 * (6.0 * theta).sin() * (4.0 * phi).cos()
                    + 0.03 * (17.0 * theta + 3.0 * phi).sin()
                    + 0.002 * noise(i as u64));
            u.map(|c| (c * r) as f32)
        })
        .collect();
    Mesh::new(positions, triangles)
}

/// An input by name: `golden` (photo to 3D's chair at 256³, read through the variable),
/// `blob-1m` (1,310,720 triangles) or `blob-5m` (5,242,880).
pub fn input(name: &str) -> Result<Mesh, String> {
    match name {
        "blob-1m" => Ok(blob(8)),
        "blob-5m" => Ok(blob(9)),
        "golden" => golden(),
        other => Err(format!("unknown input {other}")),
    }
}

fn find(folder: &Path, file: &str, depth: u32) -> Option<PathBuf> {
    let candidate = folder.join(file);
    if candidate.exists() {
        return Some(candidate);
    }
    if depth == 0 {
        return None;
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    entries.sort();
    entries.into_iter().find_map(|p| find(&p, file, depth - 1))
}

/// Photo to 3D's output for the golden chair: its 256³ grid, meshed by Sampo3D and scaled to
/// 80 mm tall, as the printable chain would.
fn golden() -> Result<Mesh, String> {
    let root = std::env::var_os(GOLDEN_VARIABLE)
        .ok_or_else(|| format!("set {GOLDEN_VARIABLE} to use the golden input"))?;
    let path = find(Path::new(&root), "chair-256.grid.json", 3)
        .ok_or_else(|| "no chair-256.grid.json under the golden folder".to_owned())?;
    let grid = sampo3d_field::FieldGrid::load(&path).map_err(|e| e.to_string())?;
    let mesh = grid.mesh().map_err(|e| e.to_string())?;
    let factor = mesh
        .scale_factor(80.0, sampo3d_mesh::Axis::Z)
        .ok_or_else(|| "the golden mesh has no height".to_owned())?;
    Ok(mesh.scaled(factor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blob_is_closed_with_its_count() {
        let mesh = blob(3);
        assert_eq!(mesh.triangle_count(), 20 * 4usize.pow(3));
        assert!(mesh.is_watertight());
        assert!(mesh.signed_volume() > 0.0);
        assert_eq!(blob(3), mesh);
    }
}
