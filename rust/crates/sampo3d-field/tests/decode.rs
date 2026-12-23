// SPDX-License-Identifier: MPL-2.0
//! The CPU reference end to end: a triplane decoded to a grid, meshed closed, made printable.

mod common;

use sampo3d_field::{BaseCut, FieldError, PrintOptions, decode, printable};

#[test]
fn a_decoded_sphere_meshes_closed_with_its_volume() {
    let r = 0.5f32;
    let (triplane, decoder) = common::sphere(r, 64);
    let grid = decode(&triplane, &decoder, 48, None).unwrap();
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
    let grid = decode(&triplane, &decoder, n, None).unwrap();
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
    let mesh = decode(&triplane, &decoder, 40, None)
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
        decode(&triplane, &decoder, 1, None),
        Err(FieldError::BadOption(_))
    ));
    decoder.meshing.iso_level = None;
    assert!(matches!(
        decode(&triplane, &decoder, 8, None),
        Err(FieldError::BadOption(_))
    ));
    // Nothing inside: no surface.
    let grid = decode(&triplane, &decoder, 8, Some(10.0)).unwrap();
    assert_eq!(grid.mesh(), Err(FieldError::NoSurface));
    let mesh = decode(&triplane, &decoder, 8, Some(0.0))
        .unwrap()
        .mesh()
        .unwrap();
    assert!(matches!(
        printable(&mesh, &PrintOptions::height(-1.0)),
        Err(FieldError::BadOption(_))
    ));
}
