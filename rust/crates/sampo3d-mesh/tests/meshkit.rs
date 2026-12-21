// SPDX-License-Identifier: MPL-2.0
//! forge-ios MeshKit's test cases (`MeshKitTests.swift`), case by case, on the core: units and
//! axes, repair, plane cut, scale and decimation. Each test names the MeshKit case it carries.
//! Expected values are MeshKit's, within the conformance vectors' tolerances (1 µm, 0.1 %)
//! where MeshKit compared at 1e-9, since the core's mesh holds `f32` positions.

mod common;

use common::*;
use sampo3d_mesh::{Axis, Mesh, Plane, RepairOptions, SourceUnits, SourceUpAxis};

fn repaired(m: &Mesh) -> (Mesh, sampo3d_mesh::RepairReport) {
    m.repaired(&RepairOptions::default())
}

// Units and axes.

/// `ConversionTests.yUpMeters`
#[test]
fn y_up_meters_become_z_up_millimeters() {
    let units = SourceUnits::OBJECT_CAPTURE;
    assert_eq!(units.to_print_space([0.0, 1.0, 0.0]), [0.0, 0.0, 1000.0]); // up stays up
    assert_eq!(units.to_print_space([0.0, 0.0, 1.0]), [0.0, -1000.0, 0.0]); // front faces −Y
    assert_eq!(units.to_print_space([1.0, 0.0, 0.0]), [1000.0, 0.0, 0.0]);
}

/// `ConversionTests.handednessKept`
#[test]
fn faces_stay_outward_through_the_turn() {
    let meters = cube([0.0; 3], [0.02, 0.03, 0.04]);
    let converted = meters.converted(&SourceUnits::OBJECT_CAPTURE);
    assert!(near_volume(converted.signed_volume(), 20.0 * 30.0 * 40.0));
    let s = size(&converted);
    assert!(near(s[0], 20.0, UM) && near(s[1], 40.0, UM) && near(s[2], 30.0, UM));
}

/// `ConversionTests.zUpCentimeters`
#[test]
fn z_up_centimeters_scale_without_turning() {
    let units = SourceUnits {
        meters_per_unit: 0.01,
        up_axis: SourceUpAxis::Z,
    };
    let p = units.to_print_space([1.0, 2.0, 3.0]);
    for (got, want) in p.iter().zip([10.0, 20.0, 30.0]) {
        assert!(near(*got, want, 1e-12));
    }
}

/// `ConversionTests.centerOnBed`
#[test]
fn centering_stands_the_mesh_on_the_bed() {
    let m = cube([5.0, 5.0, 5.0], [15.0, 25.0, 35.0]).centered_on_bed();
    let (lo, hi) = bounds(&m);
    assert_eq!(lo, [-5.0, -10.0, 0.0]);
    assert_eq!(hi, [5.0, 10.0, 30.0]);
}

// Repair.

/// `RepairTests.weldsSeams`
#[test]
fn seams_weld_into_one_watertight_piece() {
    let split_box = split(&ten());
    assert!(!split_box.health().is_watertight());
    let (m, report) = repaired(&split_box);
    assert_eq!(m.positions.len(), 8);
    assert_eq!(report.welded_vertices, 28);
    assert!(report.health.is_watertight());
    assert!(near(m.signed_volume(), 1000.0, 1e-9));
}

/// `RepairTests.fillsHoles`
#[test]
fn holes_close_and_the_volume_comes_back() {
    let sphere = ball(10.0);
    let holed = punching(&sphere, |c| c[2] < -8.0); // the bottom cap, like an unflipped scan
    assert!(holed.health().boundary_edges > 0);
    let (m, report) = repaired(&holed);
    assert_eq!(report.filled_holes, 1);
    assert!(report.health.is_watertight());
    // The patch is flat where the sphere was round: slightly less volume, never more.
    assert!(m.signed_volume() > 0.97 * sphere.signed_volume());
    assert!(m.signed_volume() <= sphere.signed_volume() + 1e-6);
}

/// `RepairTests.fillsSeveralHoles`
#[test]
fn several_holes_close_including_one_that_isnt_flat() {
    let sphere = ball(10.0);
    let holed = punching(&sphere, |c| {
        c[0] > 8.5 || c[1] > 8.5 || (c[2] > 3.0 && c[2] < 5.0 && c[0] < 0.0)
    });
    let (m, report) = repaired(&holed);
    assert!(report.filled_holes >= 2, "{report:?}");
    assert!(report.health.is_watertight());
    assert!(m.signed_volume() > 0.85 * sphere.signed_volume());
}

/// `RepairTests.orients`
#[test]
fn inside_out_and_mixed_up_faces_turn_outward() {
    let mut mixed = ten();
    for (i, t) in mixed.triangles.iter_mut().enumerate() {
        if i % 3 == 0 {
            *t = [t[0], t[2], t[1]];
        }
    }
    assert!(mixed.health().misoriented_edges > 0);
    let (m, report) = repaired(&mixed);
    assert!(report.health.is_watertight());
    assert!(m.signed_volume() > 0.0);

    let inverted = ten().flipped();
    assert!(inverted.signed_volume() < 0.0);
    assert!(repaired(&inverted).0.signed_volume() > 0.0);
}

/// `RepairTests.dropsFloaters`
#[test]
fn floating_specks_are_dropped_and_the_object_kept() {
    let both = merged(&ball(10.0), &cube([30.0; 3], [30.5; 3]));
    let (m, report) = repaired(&both);
    assert_eq!(report.removed_components, 1);
    assert_eq!(m.health().components, 1);
    assert!(bounds(&m).1[0] < 11.0);
}

/// `RepairTests.dropsDegenerates`
#[test]
fn degenerate_and_repeated_faces_go() {
    let mut m = ten();
    let first = m.triangles[0];
    m.triangles.extend([[0, 0, 1], first, [0, 1, 1]]);
    let (_, report) = repaired(&m);
    assert_eq!(report.removed_faces, 3);
    assert!(report.health.is_watertight());
}

// Plane cut.

/// `PlaneCutTests.cutsBox`
#[test]
fn a_cut_box_keeps_the_part_above_and_a_flat_closed_base() {
    let (m, report) = ten().cut(&Plane::horizontal(2.5));
    assert_eq!(report.capped_loops, 1);
    assert!(near(report.cap_area, 100.0, 1e-9));
    assert!(m.health().is_watertight());
    assert!(near(m.signed_volume(), 750.0, 1e-9));
    assert!(near(bounds(&m).0[2], 2.5, 1e-12));
    // The cap faces down.
    let base: Vec<[u32; 3]> = m
        .triangles
        .iter()
        .copied()
        .filter(|t| {
            t.iter()
                .all(|&i| near(f64::from(m.positions[i as usize][2]), 2.5, 1e-9))
        })
        .collect();
    assert!(!base.is_empty());
    for t in base {
        let [a, b, c] = t.map(|i| m.positions[i as usize].map(f64::from));
        let n = [
            (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]),
            (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]),
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]),
        ];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        assert!(n[2] / length < -0.999);
    }
}

/// `PlaneCutTests.cutsTube`
#[test]
fn a_cut_through_a_tube_leaves_a_ring_shaped_cap_with_its_hole() {
    let t = tube(5.0, 10.0, 20.0, 32);
    assert!(t.health().is_watertight());
    let (m, report) = t.cut(&Plane::horizontal(5.0));
    assert_eq!(report.capped_loops, 2);
    assert!(m.health().is_watertight());
    assert!(near(
        m.signed_volume(),
        t.signed_volume() * 0.75,
        1e-6 * t.signed_volume()
    ));
    assert!(near(
        report.cap_area,
        t.signed_volume() / 20.0,
        1e-6 * t.signed_volume()
    ));
}

/// `PlaneCutTests.cutsSphereTilted`
#[test]
fn a_tilted_cut_through_a_sphere_closes() {
    let sphere = ball(10.0);
    let plane = Plane::new([0.0, 0.0, -3.0], [0.2, 0.1, 1.0]).unwrap();
    let (m, report) = sphere.cut(&plane);
    assert_eq!(report.capped_loops, 1);
    assert!(m.health().is_watertight());
    assert!(m.signed_volume() > 0.0 && m.signed_volume() < sphere.signed_volume());
}

/// `PlaneCutTests.cutsOnFaces`
#[test]
fn cutting_along_existing_faces_replaces_them_with_the_cap() {
    let (m, _) = ten().cut(&Plane::horizontal(0.0));
    assert!(m.health().is_watertight());
    assert!(near(m.signed_volume(), 1000.0, 1e-9));
}

/// `PlaneCutTests.suggestsBase`
#[test]
fn the_suggested_base_is_the_lowest_flat_region() {
    // A box standing on a thin, wider slab of "tabletop" the scan picked up.
    let slab = cube([-10.0, -10.0, 0.0], [20.0, 20.0, 0.3]);
    let object = cube([0.0, 0.0, 0.3], [10.0, 10.0, 30.0]);
    let plane = merged(&slab, &object).suggested_base(0.2, 0.01);
    assert_eq!(plane.normal(), [0.0, 0.0, 1.0]);
    assert!(plane.point()[2] > 0.3 && plane.point()[2] < 1.5);

    // A sphere's nearly flat underside: a small flat spot, not a slice through the middle.
    let z = ball(10.0).suggested_base(0.2, 0.01).point()[2];
    assert!(z > -10.0 && z < -9.0, "{z}");

    // No flat region low down (a cone standing on its tip): a sliver off the bottom.
    let tip = mapped(&ball(10.0), |p| {
        let k = (1.0 + p[2] / 10.0) / 2.0;
        [p[0] * k, p[1] * k, p[2]]
    });
    let z = tip.suggested_base(0.2, 0.01).point()[2];
    assert!(near(z, -10.0 + 0.2, 1e-6), "{z}");
}

// Scale.

/// `ScaleTests.matchesDimension`
#[test]
fn scale_matches_a_measured_width_on_every_axis() {
    let b = cube([0.0; 3], [40.0, 20.0, 10.0]);
    let factor = b.scale_factor(42.1, Axis::X).unwrap();
    let scaled = b.scaled(factor);
    let s = size(&scaled);
    assert!(near(s[0], 42.1, UM));
    assert!(near(s[1], 20.0 * factor, UM));
    assert!(near(bounds(&scaled).0[2], 0.0, 1e-12)); // still on its base
    assert!(near_volume(
        scaled.signed_volume(),
        b.signed_volume() * factor.powi(3)
    ));
}

/// `ScaleTests.refusesNonsense`
#[test]
fn no_factor_for_a_flat_axis_or_a_bad_target() {
    let flat = Mesh::new(
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![[0, 1, 2]],
    );
    assert_eq!(flat.scale_factor(5.0, Axis::Z), None);
    assert_eq!(ten().scale_factor(0.0, Axis::X), None);
    assert_eq!(ten().scale_factor(f64::NEG_INFINITY, Axis::X), None);
    assert_eq!(ten().scale_factor(f64::NAN, Axis::X), None);
}

// Decimation.

/// `DecimationTests.decimatesSphere`
#[test]
fn decimation_reaches_the_budget_watertight_with_the_shape_kept() {
    let sphere = sphere(20.0, [0.0; 3], 60, 120);
    assert!(sphere.triangle_count() > 14_000);
    let small = sphere.decimated(2_000);
    assert!(small.triangle_count() <= 2_000);
    assert!(small.triangle_count() > 1_500, "{}", small.triangle_count());
    assert!(small.health().is_watertight());
    assert!((small.signed_volume() - sphere.signed_volume()).abs() / sphere.signed_volume() < 0.03);
    let s = size(&small);
    assert!(near(s[0], 40.0, 1.0) && near(s[2], 40.0, 1.0));
}

/// `DecimationTests.flatSides`
#[test]
fn a_flat_sided_box_loses_its_extra_triangles_without_changing_shape() {
    let based = ten().cut(&Plane::horizontal(3.0)).0;
    let small = based.decimated(12);
    assert!(small.health().is_watertight());
    assert!(near(small.signed_volume(), 700.0, 1e-6));
}

/// `DecimationTests.underBudget`
#[test]
fn below_the_budget_nothing_changes() {
    assert_eq!(ten().decimated(1_000), ten());
}

// Beyond MeshKit's cases: the core's own promises.

#[test]
fn bad_indices_and_empty_meshes_never_panic() {
    let broken = Mesh::new(vec![[0.0; 3], [1.0, 0.0, 0.0]], vec![[0, 1, 7], [0, 1, 1]]);
    let (m, report) = repaired(&broken);
    assert!(m.is_empty());
    assert_eq!(report.health.components, 0);
    assert_eq!(broken.cut(&Plane::horizontal(0.5)).0.triangle_count(), 0);
    assert_eq!(
        Mesh::default().suggested_base(0.2, 0.01),
        Plane::horizontal(0.0)
    );
    assert_eq!(Mesh::default().centered_on_bed(), Mesh::default());
    assert_eq!(Mesh::default().decimated(4), Mesh::default());
    assert!(Plane::new([0.0; 3], [0.0; 3]).is_none());
    assert!(Plane::new([f64::NAN, 0.0, 0.0], [0.0, 0.0, 1.0]).is_none());
}

#[test]
fn positions_past_the_welds_grid_never_overflow() {
    // f32::MAX over a tiny tolerance saturates the grid cell; its neighbors must not wrap.
    let far = Mesh::new(
        vec![[f32::MAX, f32::MAX, -f32::MAX], [0.0; 3], [1.0, 0.0, 0.0]],
        vec![[0, 1, 2]],
    );
    let _ = far.welded_within(1e-300);
    let options = RepairOptions {
        weld_tolerance: 1e-300,
        ..RepairOptions::default()
    };
    let _ = far.repaired(&options);
    let infinite = Mesh::new(
        vec![[f32::INFINITY, f32::NAN, 0.0], [0.0; 3], [1.0, 0.0, 0.0]],
        vec![[0, 1, 2]],
    );
    let _ = infinite.repaired(&RepairOptions::default());
    let _ = infinite.cut(&Plane::horizontal(0.5));
    let _ = infinite.decimated(4);
}

#[test]
fn decimation_under_the_budget_leaves_out_bad_triangles_too() {
    let mut m = ten();
    m.triangles.push([0, 1, 99]);
    let kept = m.decimated(1_000);
    assert_eq!(kept.triangle_count(), 12);
    assert!(kept.indices_valid());
    assert_eq!(kept.positions, ten().positions);
}

#[test]
fn a_stop_ends_long_tools_with_cancelled() {
    let big = sphere(20.0, [0.0; 3], 60, 120);
    assert_eq!(
        big.decimated_until(2_000, &|| true),
        Err(sampo3d_mesh::Cancelled)
    );
    assert_eq!(
        split(&big).repaired_until(&RepairOptions::default(), &|| true),
        Err(sampo3d_mesh::Cancelled)
    );
    assert_eq!(
        big.cut_until(&Plane::horizontal(0.0), &|| true),
        Err(sampo3d_mesh::Cancelled)
    );
}
