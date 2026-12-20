// SPDX-License-Identifier: MPL-2.0
use sampo3d_mesh::{Bounds, Mesh, MeshError};

fn unit_cube() -> Mesh {
    Mesh::axis_box([0.0; 3], [1.0; 3])
}

#[test]
fn unit_cube_measures() {
    let cube = unit_cube();
    assert!((cube.signed_volume() - 1.0).abs() < 1e-12);
    assert!((cube.surface_area() - 6.0).abs() < 1e-12);
    assert_eq!(
        cube.bounds(),
        Some(Bounds {
            min: [0.0; 3],
            max: [1.0; 3]
        })
    );
    assert_eq!(cube.piece_count(), 1);
    assert!(cube.is_watertight());
    let stats = cube.stats();
    assert_eq!(stats.triangles, 12);
    assert!(stats.watertight);
}

#[test]
fn box_volume_scales() {
    let b = Mesh::axis_box([-10.0, -5.0, 0.0], [10.0, 5.0, 3.0]);
    assert!((b.signed_volume() - 600.0).abs() < 1e-9);
    assert_eq!(b.bounds().unwrap().size(), [20.0, 10.0, 3.0]);
}

#[test]
fn missing_triangle_is_not_watertight() {
    let mut cube = unit_cube();
    cube.triangles.pop();
    assert!(!cube.is_watertight());
}

#[test]
fn duplicate_triangle_is_not_watertight() {
    let mut cube = unit_cube();
    cube.triangles.push(cube.triangles[0]);
    assert!(!cube.is_watertight());
}

#[test]
fn one_flipped_triangle_is_not_watertight() {
    let mut cube = unit_cube();
    let t = cube.triangles[0];
    cube.triangles[0] = [t[0], t[2], t[1]];
    assert!(!cube.is_watertight());
}

#[test]
fn two_disjoint_cubes_are_two_pieces() {
    let mut mesh = unit_cube();
    mesh.append(&unit_cube().translated([3.0, 0.0, 0.0]));
    assert_eq!(mesh.piece_count(), 2);
    assert!(mesh.is_watertight());
    assert!((mesh.signed_volume() - 2.0).abs() < 1e-12);
}

#[test]
fn flipping_winding_flips_volume_sign() {
    let flipped = unit_cube().flipped();
    assert!((flipped.signed_volume() + 1.0).abs() < 1e-12);
    assert!(flipped.is_watertight());
}

#[test]
fn empty_mesh() {
    let mesh = Mesh::default();
    assert_eq!(mesh.bounds(), None);
    assert_eq!(mesh.signed_volume(), 0.0);
    assert_eq!(mesh.piece_count(), 0);
    assert!(!mesh.is_watertight());
}

#[test]
fn bad_indices_never_panic() {
    let mut cube = unit_cube();
    cube.triangles.push([0, 1, 99]);
    assert!(!cube.indices_valid());
    assert!(!cube.is_watertight());
    assert!((cube.signed_volume() - 1.0).abs() < 1e-12);
    assert_eq!(cube.piece_count(), 1);
    assert_eq!(cube.welded().triangle_count(), 12);
}

#[test]
fn flat_indices_round_trip() {
    let cube = unit_cube();
    let flat = cube.flat_indices();
    assert_eq!(Mesh::from_flat(cube.positions.clone(), &flat), Ok(cube));
    assert_eq!(
        Mesh::from_flat(vec![[0.0; 3]], &[0, 0]),
        Err(MeshError::IndexCount(2))
    );
    assert_eq!(
        Mesh::from_flat(vec![[0.0; 3]], &[0, 0, 1]),
        Err(MeshError::IndexOutOfRange {
            index: 1,
            positions: 1
        })
    );
}

#[test]
fn welding_an_unindexed_cube_closes_it() {
    let cube = unit_cube();
    let mut soup = Mesh::default();
    for t in &cube.triangles {
        let base = soup.positions.len() as u32;
        soup.positions
            .extend(t.iter().map(|&i| cube.positions[i as usize]));
        soup.triangles.push([base, base + 1, base + 2]);
    }
    assert!(!soup.is_watertight());
    assert_eq!(soup.piece_count(), 12);
    let welded = soup.welded();
    assert_eq!(welded.positions.len(), 8);
    assert!(welded.is_watertight());
    assert_eq!(welded.piece_count(), 1);
}

#[test]
fn append_keeps_bad_indices_invalid() {
    let mut bad = unit_cube();
    bad.triangles.push([0, 1, 8]);
    let mut mesh = unit_cube();
    mesh.append(&bad);
    assert_eq!(mesh.positions.len(), 16);
    assert_eq!(mesh.triangles.last(), Some(&[8, 9, u32::MAX]));
    assert!(!mesh.indices_valid());
    let mut huge = Mesh::default();
    huge.append(&Mesh::new(vec![], vec![[u32::MAX, 0, 1]]));
    assert!(!huge.indices_valid());
}
