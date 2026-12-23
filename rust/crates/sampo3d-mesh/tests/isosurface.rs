// SPDX-License-Identifier: MPL-2.0
//! Surface extraction on analytic fields: each surface comes out closed, oriented outward, and
//! with the volume it should have (h3ckman/sampo-3d#72).

use sampo3d_mesh::{F16Bits, Inside, IsoGrid, IsoGridError, Mesh, Samples};

/// Samples `f` on an n³ grid over [−extent, extent]³, z fastest.
fn sample(n: usize, extent: f64, f: impl Fn(f64, f64, f64) -> f64) -> Vec<f32> {
    let at = |i: usize| -extent + 2.0 * extent * i as f64 / (n - 1) as f64;
    let mut values = Vec::with_capacity(n * n * n);
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                values.push(f(at(i), at(j), at(k)) as f32);
            }
        }
    }
    values
}

fn mesh(values: &[f32], n: usize, extent: f64, level: f32, inside: Inside) -> Mesh {
    Mesh::isosurface(&IsoGrid {
        values: Samples::F32(values),
        shape: [n, n, n],
        min: [-extent; 3],
        max: [extent; 3],
        level,
        inside,
    })
    .expect("a valid grid")
}

fn assert_closed(mesh: &Mesh) {
    let health = mesh.health();
    assert!(health.is_watertight(), "not watertight: {health:?}");
    assert!(mesh.signed_volume() > 0.0, "inside out");
}

fn within(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs() / expected;
    assert!(
        error < share,
        "{actual} vs {expected}: {:.3} % off",
        error * 100.0
    );
}

#[test]
fn a_sphere_closes_with_its_volume() {
    let (n, extent, r) = (48, 1.0, 0.7);
    // A signed distance: inside is less.
    let values = sample(n, extent, |x, y, z| (x * x + y * y + z * z).sqrt() - r);
    let sphere = mesh(&values, n, extent, 0.0, Inside::Less);
    assert_closed(&sphere);
    assert_eq!(sphere.piece_count(), 1);
    within(
        sphere.signed_volume(),
        4.0 / 3.0 * std::f64::consts::PI * r.powi(3),
        0.01,
    );
}

#[test]
fn a_density_sphere_matches_the_distance_sphere() {
    // The same sphere as a density (inside is greater), with TripoSR's level of 25.
    let (n, extent, r) = (40, 1.0, 0.6);
    let values = sample(n, extent, |x, y, z| {
        25.0 + 100.0 * (r - (x * x + y * y + z * z).sqrt())
    });
    let sphere = mesh(&values, n, extent, 25.0, Inside::Greater);
    assert_closed(&sphere);
    within(
        sphere.signed_volume(),
        4.0 / 3.0 * std::f64::consts::PI * r.powi(3),
        0.01,
    );
}

#[test]
fn a_torus_closes_with_its_volume_and_hole() {
    let (n, extent, big, small) = (64, 1.0, 0.6, 0.25);
    let values = sample(n, extent, |x, y, z| {
        let ring = (x * x + y * y).sqrt() - big;
        (ring * ring + z * z).sqrt() - small
    });
    let torus = mesh(&values, n, extent, 0.0, Inside::Less);
    assert_closed(&torus);
    assert_eq!(torus.piece_count(), 1);
    within(
        torus.signed_volume(),
        2.0 * std::f64::consts::PI.powi(2) * big * small * small,
        0.01,
    );
    // Genus 1: V − E + F = 0.
    let faces = torus.triangle_count() as i64;
    let euler = torus.welded().positions.len() as i64 - faces * 3 / 2 + faces;
    assert_eq!(euler, 0);
}

#[test]
fn a_plate_one_cell_thick_closes() {
    let (n, extent) = (41, 1.0);
    let step = 2.0 * extent / (n - 1) as f64;
    let half = 0.6;
    // Inside on the one layer of samples at z = 0 only; the neighbors at ±step are as far
    // outside, so the surface crosses halfway: one cell thick.
    let values = sample(n, extent, |x, y, z| {
        (step / 2.0 - z.abs()).min(half - x.abs().max(y.abs()))
    });
    let plate = mesh(&values, n, extent, 0.0, Inside::Greater);
    assert_closed(&plate);
    assert_eq!(plate.piece_count(), 1);
    let bounds = plate.bounds().expect("not empty");
    within(f64::from(bounds.max[2] - bounds.min[2]), step, 0.01);
    // Marching cubes chamfers the rim by about half a cell all round.
    within(
        plate.signed_volume(),
        (2.0 * half - step).powi(2) * step,
        0.03,
    );
}

#[test]
fn a_shape_cut_by_the_grid_edge_is_capped() {
    // A sphere bigger than the grid: everything is inside, so the skin is the padding's box,
    // half a cell beyond the outer samples, its edges and corners chamfered.
    let (n, extent) = (10, 1.0);
    let values = sample(n, extent, |x, y, z| (x * x + y * y + z * z).sqrt() - 5.0);
    let block = mesh(&values, n, extent, 0.0, Inside::Less);
    assert_closed(&block);
    let half_side = extent + extent / (n - 1) as f64;
    let bounds = block.bounds().expect("not empty");
    for a in 0..3 {
        assert!((f64::from(bounds.min[a]) + half_side).abs() < 1e-5);
        assert!((f64::from(bounds.max[a]) - half_side).abs() < 1e-5);
    }
    within(block.signed_volume(), (2.0 * half_side).powi(3), 0.02);
}

#[test]
fn random_fields_always_close() {
    // A small linear congruential generator: the same noise every run.
    let mut seed = 0x2545_f491_u64;
    let mut noise = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as f64 / (1u64 << 31) as f64) as f32 - 0.5
    };
    for _ in 0..200 {
        let n = 7;
        let values: Vec<f32> = (0..n * n * n).map(|_| noise()).collect();
        let surface = mesh(&values, n, 1.0, 0.0, Inside::Greater);
        assert!(surface.health().is_watertight(), "{:?}", surface.health());
        assert!(surface.signed_volume() > 0.0);
    }
}

#[test]
fn nothing_inside_is_empty() {
    let values = vec![0.0f32; 27];
    assert!(mesh(&values, 3, 1.0, 1.0, Inside::Greater).is_empty());
    // NaN is never inside.
    let values = vec![f32::NAN; 27];
    assert!(mesh(&values, 3, 1.0, 0.0, Inside::Greater).is_empty());
}

#[test]
fn bad_grids_are_refused() {
    let values = vec![0.0f32; 8];
    let grid = |shape, min, max, level| IsoGrid {
        values: Samples::F32(&values),
        shape,
        min,
        max,
        level,
        inside: Inside::Greater,
    };
    assert_eq!(
        Mesh::isosurface(&grid([1, 2, 4], [0.0; 3], [1.0; 3], 0.0)),
        Err(IsoGridError::BadShape([1, 2, 4]))
    );
    // Too many vertices for u32 indices once padded, though the values would fit.
    let huge = [2, 2, 160_000_000];
    assert_eq!(
        Mesh::isosurface(&grid(huge, [0.0; 3], [1.0; 3], 0.0)),
        Err(IsoGridError::BadShape(huge))
    );
    // A shape whose product overflows.
    assert_eq!(
        Mesh::isosurface(&grid([usize::MAX, 2, 2], [0.0; 3], [1.0; 3], 0.0)),
        Err(IsoGridError::BadShape([usize::MAX, 2, 2]))
    );
    assert_eq!(
        Mesh::isosurface(&grid([2, 2, 3], [0.0; 3], [1.0; 3], 0.0)),
        Err(IsoGridError::WrongLength {
            expected: 12,
            actual: 8
        })
    );
    assert_eq!(
        Mesh::isosurface(&grid([2, 2, 2], [0.0; 3], [0.0, 1.0, 1.0], 0.0)),
        Err(IsoGridError::BadBounds)
    );
    assert_eq!(
        Mesh::isosurface(&grid([2, 2, 2], [0.0; 3], [1.0; 3], f32::NAN)),
        Err(IsoGridError::BadLevel)
    );
}

/// `v`, already a multiple of 2⁻¹⁰ in −2..2, as the half it is exactly.
fn half(v: f32) -> F16Bits {
    if v == 0.0 {
        return F16Bits(0);
    }
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    assert!((1..31).contains(&exponent), "{v} isn't a normal half");
    assert_eq!(bits & 0x1fff, 0, "{v} has more bits than a half");
    F16Bits(sign | ((exponent as u16) << 10) | ((bits >> 13) & 0x3ff) as u16)
}

#[test]
fn a_16_bit_grid_meshes_as_the_same_grid_widened_first() {
    // A sphere's signed distance, kept to numbers a half holds exactly.
    let n = 20;
    let at = |i: usize| -1.0 + 2.0 * i as f32 / (n - 1) as f32;
    let mut halves = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let d = (at(i).powi(2) + at(j).powi(2) + at(k).powi(2)).sqrt() - 0.7;
                halves.push(half((d * 1024.0).round() / 1024.0));
            }
        }
    }
    let widened: Vec<f32> = halves.iter().map(|h| h.to_f32()).collect();
    let grid = |values| IsoGrid {
        values,
        shape: [n; 3],
        min: [-1.0; 3],
        max: [1.0; 3],
        level: 0.0,
        inside: Inside::Less,
    };
    let from_halves = Mesh::isosurface(&grid(Samples::F16(&halves))).unwrap();
    let from_floats = Mesh::isosurface(&grid(Samples::F32(&widened))).unwrap();
    assert!(!from_halves.is_empty());
    assert_eq!(from_halves.triangles, from_floats.triangles);
    let bits =
        |m: &Mesh| -> Vec<u32> { m.positions.iter().flatten().map(|p| p.to_bits()).collect() };
    assert_eq!(bits(&from_halves), bits(&from_floats));
}
