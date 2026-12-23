// SPDX-License-Identifier: MPL-2.0
//! The CPU reference end to end: a triplane decoded to a grid, meshed closed, made printable.

mod common;

use sampo3d_field::{BaseCut, DecodeOptions, FieldError, PrintOptions, decode, printable};

#[test]
fn a_decoded_sphere_meshes_closed_with_its_volume() {
    let r = 0.5f32;
    let (triplane, decoder) = common::sphere(r, 64);
    let grid = decode(&triplane, &decoder, &DecodeOptions::resolution(48)).unwrap();
    assert_eq!(grid.shape(), [48; 3]);
    assert_eq!(grid.min(), [-f64::from(0.87f32); 3]);
    let mesh = grid.mesh().unwrap();
    assert!(mesh.is_watertight());
    assert_eq!(mesh.piece_count(), 1);
    let expected = 4.0 / 3.0 * std::f64::consts::PI * f64::from(r).powi(3);
    let error = (mesh.signed_volume() - expected).abs() / expected;
    assert!(
        error < 0.02,
        "volume {} vs {expected}",
        mesh.signed_volume()
    );
}

#[test]
fn the_grid_matches_point_queries() {
    // decode's grid is the decoder at TripoSR's grid points, linspace(0, 1, n) scaled to the
    // radius.
    let mut noise = common::Noise::new(7);
    let triplane = common::random_triplane(&mut noise, 4, 8, 1.0);
    let decoder = common::random_decoder(&mut noise, 12, 16, 3);
    let n = 9;
    let grid = decode(&triplane, &decoder, &DecodeOptions::resolution(n)).unwrap();
    for (i, j, k) in [(0, 0, 0), (8, 8, 8), (3, 5, 7), (4, 4, 4)] {
        let at = |i: usize| -0.87f32 + 1.74 * i as f32 / (n - 1) as f32;
        let sample = decoder.query(&triplane, [at(i), at(j), at(k)]).unwrap();
        let value = grid.values()[(i * n + j) * n + k];
        assert!(
            (value - sample.density).abs() <= 1e-5 * value.abs().max(1.0),
            "{value} vs {sample:?}"
        );
    }
}

#[test]
fn a_decoded_sphere_is_printable_at_the_height_asked() {
    let (triplane, decoder) = common::sphere(0.6, 64);
    let mesh = decode(&triplane, &decoder, &DecodeOptions::resolution(40))
        .unwrap()
        .mesh()
        .unwrap();
    let (printed, report) = printable(&mesh, &PrintOptions::height(30.0)).unwrap();
    assert!(report.closed, "{report:?}");
    assert_eq!(report.triangle_count, printed.triangle_count());
    let size = report.bounds.size();
    assert!((size[2] - 30.0).abs() < 1e-3, "{size:?}");
    assert!(report.bounds.min[2].abs() < 1e-4);
    // Centered on the bed.
    assert!((report.bounds.min[0] + report.bounds.max[0]).abs() < 1e-3);
    // The base is flat: a cap was cut.
    let cut = report.cut.expect("a suggested base");
    assert_eq!(cut.capped_loops, 1);
    assert!(cut.cap_area > 0.0);
    // Without a base cut the sphere keeps its round bottom and needs no cap.
    let options = PrintOptions {
        base: BaseCut::None,
        ..PrintOptions::height(30.0)
    };
    let (_, report) = printable(&mesh, &options).unwrap();
    assert!(report.closed && report.cut.is_none());
}

#[test]
fn bad_options_are_refused() {
    let (triplane, mut decoder) = common::sphere(0.5, 16);
    assert!(matches!(
        decode(&triplane, &decoder, &DecodeOptions::resolution(1)),
        Err(FieldError::BadOption(_))
    ));
    decoder.meshing.iso_level = None;
    assert!(matches!(
        decode(&triplane, &decoder, &DecodeOptions::resolution(8)),
        Err(FieldError::BadOption(_))
    ));
    // Nothing inside: no surface.
    let grid = decode(
        &triplane,
        &decoder,
        &DecodeOptions {
            iso_level: Some(10.0),
            ..DecodeOptions::resolution(8)
        },
    )
    .unwrap();
    assert_eq!(grid.mesh(), Err(FieldError::NoSurface));
    let mesh = decode(
        &triplane,
        &decoder,
        &DecodeOptions {
            iso_level: Some(0.0),
            ..DecodeOptions::resolution(8)
        },
    )
    .unwrap()
    .mesh()
    .unwrap();
    assert!(matches!(
        printable(&mesh, &PrintOptions::height(-1.0)),
        Err(FieldError::BadOption(_))
    ));
}

/// An object-like field: a ball with a ring above it, n samples a side over −0.87..0.87.
fn ball_and_ring(n: usize) -> sampo3d_field::FieldGrid {
    let at = |i: usize| -0.87 + 1.74 * i as f64 / (n - 1) as f64;
    let mut values = Vec::with_capacity(n * n * n);
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let (x, y, z) = (at(i), at(j), at(k));
                let ball = (x * x + y * y + (z + 0.2).powi(2)).sqrt() - 0.4;
                let ring =
                    (((x * x + y * y).sqrt() - 0.45).powi(2) + (z - 0.3).powi(2)).sqrt() - 0.12;
                values.push(ball.min(ring) as f32);
            }
        }
    }
    sampo3d_field::FieldGrid::new(
        [n; 3],
        [-0.87; 3],
        [0.87; 3],
        values,
        0.0,
        sampo3d_field::Inside::Less,
    )
    .unwrap()
}

/// At 256³ and 40 mm a cell is about 0.15 mm, so crossing points the extraction keeps apart
/// (at least 0.001 of an edge from its ends) can sit closer than the scan repair's 0.001 mm
/// weld. The extracted mesh shares its vertices already, so the chain repairs it without
/// welding, and the result stays closed.
#[test]
fn a_256_grid_at_40_mm_stays_closed_without_welding() {
    let mesh = ball_and_ring(256).mesh().unwrap();
    assert!(mesh.is_watertight());
    let (_, report) = printable(&mesh, &PrintOptions::height(40.0)).unwrap();
    assert!(report.closed, "{report:?}");
    assert_eq!(report.repair.welded_vertices, 0);
    assert_eq!(report.repair.removed_faces, 0);
    // What the scan default would do to the same mesh: the evidence for not welding.
    let scan = PrintOptions {
        repair: sampo3d_mesh::RepairOptions::default(),
        ..PrintOptions::height(40.0)
    };
    let (_, welded) = printable(&mesh, &scan).unwrap();
    eprintln!(
        "scan weld at 40 mm: {} vertices welded, {} faces removed, closed {}",
        welded.repair.welded_vertices, welded.repair.removed_faces, welded.closed
    );
}

#[test]
fn resolution_and_budget_are_checked_before_allocating() {
    let (triplane, decoder) = common::sphere(0.5, 16);
    assert!(matches!(
        decode(&triplane, &decoder, &DecodeOptions::resolution(513)),
        Err(FieldError::BadOption(_))
    ));
    let peak = sampo3d_field::cpu_decode_peak_bytes(&triplane, &decoder, 512);
    assert!(peak > 512 * 512 * 512 * 4);
    // A 512³ grid with a 64 MiB budget: refused without allocating 512 MiB.
    let options = DecodeOptions {
        memory_budget: Some(64 << 20),
        ..DecodeOptions::resolution(512)
    };
    assert_eq!(
        decode(&triplane, &decoder, &options),
        Err(FieldError::OverMemoryBudget {
            needed: peak,
            budget: 64 << 20
        })
    );
}
