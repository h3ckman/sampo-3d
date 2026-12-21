// SPDX-License-Identifier: MPL-2.0
//! The core against forge-ios MeshKit's own output: the same scenarios run through MeshKit
//! (forge-ios commit `56930436`, release build on macOS, sources rounded to `f32` as Model I/O
//! gives them) gave the numbers below. The core matches them to triangle counts exactly and
//! volumes within 1e-6 (relative): a scan saved before the app's switch reopens the same.

mod common;

use common::*;
use sampo3d_mesh::{Axis, Mesh, Operation, Plane, Recipe, RepairOptions, SourceUnits};

struct Expected {
    triangles: usize,
    volume: f64,
    min: [f64; 3],
    max: [f64; 3],
}

fn holds(name: &str, m: &Mesh, e: Expected) {
    assert!(m.health().is_watertight(), "{name}");
    assert_eq!(m.triangle_count(), e.triangles, "{name}");
    let v = m.signed_volume();
    assert!(
        (v - e.volume).abs() <= 1e-6 * e.volume,
        "{name}: volume {v}, MeshKit {}",
        e.volume
    );
    let (lo, hi) = bounds(&m.compacted());
    for k in 0..3 {
        assert!(
            near(lo[k], e.min[k], UM),
            "{name}: min[{k}] {}, MeshKit {}",
            lo[k],
            e.min[k]
        );
        assert!(
            near(hi[k], e.max[k], UM),
            "{name}: max[{k}] {}, MeshKit {}",
            hi[k],
            e.max[k]
        );
    }
}

#[test]
fn the_spec_recipe_replays_as_meshkit_does() {
    let recipe: Recipe = serde_json::from_str(include_str!("fixtures/mesh-recipe.json")).unwrap();
    let source = mapped(&ball(0.015), |p| [p[0], p[2], -p[1]]);
    let e = 15.404999655671416;
    holds(
        "spec",
        &recipe.apply(&source).unwrap(),
        Expected {
            triangles: 2206,
            volume: 15181.31725619078,
            min: [-e, -e, 0.0],
            max: [e, e, 30.091099655671417],
        },
    );
}

#[test]
fn a_scan_pipeline_ends_where_meshkits_does() {
    let source = mapped(&sphere(0.02, [0.0; 3], 30, 60), |p| [p[0], p[2], -p[1]]);
    let source = split(&punching(&source, |c| c[1] < -0.018));
    let mut prep = vec![
        Operation::ConvertUnits {
            units: SourceUnits::OBJECT_CAPTURE,
        },
        Operation::Repair {
            options: RepairOptions::default(),
        },
    ];
    prep.push(Operation::Decimate {
        target_triangles: 2_000,
    });
    let prepared = Recipe::new(prep.clone()).apply(&source).unwrap();
    let cut = prepared.suggested_base(0.2, 0.01);
    assert!(near(cut.point()[2], -17.574089643550277, UM));
    let finished = |factor: f64| {
        let mut steps = prep.clone();
        steps.push(Operation::PlaneCut {
            plane: cut,
            suggested: true,
        });
        steps.push(Operation::Repair {
            options: RepairOptions {
                weld_tolerance: 0.001,
                minimum_component_share: 0.0,
                fill_holes: true,
            },
        });
        if factor != 1.0 {
            steps.push(Operation::Scale {
                factor,
                reference: None,
            });
        }
        steps.push(Operation::CenterOnBed);
        Recipe::new(steps).apply(&source).unwrap()
    };
    let factor = finished(1.0).scale_factor(41.0, Axis::X).unwrap();
    assert!(near(factor, 1.0250000229105358, 1e-6));
    holds(
        "pipeline",
        &finished(factor),
        Expected {
            triangles: 2048,
            volume: 35529.74491553995,
            min: [-20.5, -20.5, 0.0],
            max: [20.5, 20.5, 38.51344228727085],
        },
    );
}

#[test]
fn decimation_lands_on_meshkits_mesh() {
    holds(
        "decimate",
        &sphere(20.0, [0.0; 3], 60, 120).decimated(2_000),
        Expected {
            triangles: 2000,
            volume: 33407.44164703164,
            min: [-20.012321979660666, -20.01232197966065, -19.99240349724967],
            max: [20.012321979660676, 20.01232197966067, 19.989429053564127],
        },
    );
}

#[test]
fn repair_and_cut_land_on_meshkits_meshes() {
    let holed = punching(&ball(10.0), |c| {
        c[0] > 8.5 || c[1] > 8.5 || (c[2] > 3.0 && c[2] < 5.0 && c[0] < 0.0)
    });
    let (m, report) = holed.repaired(&RepairOptions::default());
    assert_eq!(
        (
            report.filled_holes,
            report.added_faces,
            report.welded_vertices,
            report.removed_faces
        ),
        (2, 96, 0, 0)
    );
    holds(
        "repair",
        &m,
        Expected {
            triangles: 2004,
            volume: 3712.2488072941846,
            min: [-10.0, -10.0, -10.0],
            max: [8.923991203308105, 8.923991203308105, 10.0],
        },
    );
    let plane = Plane::new([0.0, 0.0, -3.0], [0.2, 0.1, 1.0]).unwrap();
    let (m, report) = ball(10.0).cut(&plane);
    assert_eq!(report.capped_loops, 1);
    assert!(near(report.cap_area, 285.54515914340413, 1e-9));
    holds(
        "tilted",
        &m,
        Expected {
            triangles: 1520,
            volume: 2967.8359904053455,
            min: [-10.0, -10.0, -4.939655050993861],
            max: [10.0, 10.0, 10.0],
        },
    );
}
