// SPDX-License-Identifier: MPL-2.0
//! Spacer, Round Holder, Box with Lid, Block and Basic Shape: what they build and what they
//! check, beyond the conformance vectors.

mod common;

use common::{build, genus};
use sampo3d_catalog::{BoxWithLid, LIP_THICKNESS, registry};
use sampo3d_generators::{BuildError, Context, Finding, Generator};
use serde_json::{Value, json};

const PARTS: [&str; 5] = [
    "spacer",
    "round-holder",
    "box-with-lid",
    "block",
    "basic-shape",
];

fn check(id: &str, values: Value) -> Vec<Finding> {
    registry().check(id, &values, &Context::default())
}

fn keys(findings: &[Finding]) -> Vec<&str> {
    findings.iter().map(|f| f.key.as_str()).collect()
}

fn refused(id: &str, values: Value) -> Vec<String> {
    match build(id, values.clone()) {
        Err(BuildError::Invalid { findings }) => findings.into_iter().map(|f| f.key).collect(),
        other => panic!("{id} {values}: {other:?}"),
    }
}

#[test]
fn defaults_build_watertight_parts_on_the_bed_without_findings() {
    for id in PARTS {
        let built = build(id, json!({})).unwrap();
        assert_eq!(built.findings, Vec::new(), "{id}");
        let expected_parts = if id == "box-with-lid" { 2 } else { 1 };
        assert_eq!(built.parts.len(), expected_parts, "{id}");
        for part in built.parts.iter() {
            assert!(part.mesh.is_watertight(), "{id}/{}", part.id);
            assert_eq!(part.mesh.piece_count(), 1, "{id}/{}", part.id);
        }
        let b = built.parts.stats().bounds.unwrap();
        assert!(b.min[2].abs() < 1e-6, "{id} stands on Z = 0");
        for k in 0..2 {
            assert!((b.min[k] + b.max[k]).abs() < 1e-4, "{id} centered");
        }
    }
}

#[test]
fn every_basic_shape_builds_one_watertight_piece() {
    for (shape, holes) in [
        ("box", 0),
        ("cylinder", 0),
        ("tube", 1),
        ("hex_prism", 0),
        ("cone", 0),
        ("pyramid", 0),
    ] {
        let built = build("basic-shape", json!({"shape": shape})).unwrap();
        let mesh = &built.parts.parts[0].mesh;
        assert!(mesh.is_watertight(), "{shape}");
        assert_eq!(mesh.piece_count(), 1, "{shape}");
        assert_eq!(genus(mesh), holes, "{shape}");
    }
}

#[test]
fn a_spacer_and_a_holder_have_their_holes() {
    let spacer = build("spacer", json!({})).unwrap();
    assert_eq!(
        genus(&spacer.parts.parts[0].mesh),
        1,
        "the hole goes through"
    );
    let holder = build("round-holder", json!({})).unwrap();
    assert_eq!(genus(&holder.parts.parts[0].mesh), 0, "a cup has a floor");
}

#[test]
fn the_lid_sits_inside_the_box_with_its_clearance() {
    let values =
        json!({"inner_width": 60, "inner_depth": 40, "inner_height": 25, "clearance": 0.3});
    let built = build("box-with-lid", values.clone()).unwrap();
    let ids: Vec<&str> = built.parts.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["box", "lid"]);
    let tray = built.parts.get("box").unwrap().mesh.bounds().unwrap();
    let lid = built.parts.get("lid").unwrap().mesh.bounds().unwrap();
    // Side by side, 10 mm apart, the box on the left.
    assert!(tray.max[0] < 0.0 && lid.min[0] > 0.0);
    assert!((lid.min[0] - tray.max[0] - 10.0).abs() < 1e-4);
    // The lid as big as the box's outside; the lip 5 mm above a 2 mm plate.
    assert!((lid.size()[0] - tray.size()[0]).abs() < 1e-4);
    assert!((lid.size()[2] - 7.0).abs() < 1e-4);
    let b = BoxWithLid::from_values(&values, &Context::default()).unwrap();
    assert_eq!(b.lip(), [59.4, 39.4]);
    assert_eq!(b.outside(), [64.0, 44.0, 27.0]);
}

#[test]
fn impossible_values_are_findings() {
    // A hole as wide as the ring.
    let findings = check(
        "spacer",
        json!({"outer_diameter": 10, "hole_diameter": 9.5}),
    );
    assert_eq!(keys(&findings), ["spacer.hole_too_wide"]);
    assert!(findings[0].is_error());
    assert_eq!(findings[0].settings, ["hole_diameter", "outer_diameter"]);
    assert_eq!(findings[0].arguments["maximum"], 9.0);
    assert_eq!(
        check("spacer", json!({"outer_diameter": 10, "hole_diameter": 9})),
        Vec::new()
    );
    assert_eq!(
        refused("spacer", json!({"outer_diameter": 10, "hole_diameter": 12})),
        ["spacer.hole_too_wide"]
    );

    // A cup no deeper than its floor.
    let findings = check("round-holder", json!({"height": 2.5, "wall": 2}));
    assert_eq!(keys(&findings), ["round-holder.too_shallow"]);
    assert_eq!(findings[0].arguments["minimum"], 3.0);
    assert_eq!(
        check("round-holder", json!({"height": 3, "wall": 2})),
        Vec::new()
    );

    // A lid with no room for its lip.
    let findings = check(
        "box-with-lid",
        json!({"inner_width": 3.5, "inner_depth": 40, "clearance": 0.6}),
    );
    assert_eq!(keys(&findings), ["box-with-lid.no_room_for_lip"]);
    assert_eq!(findings[0].arguments["lip"], LIP_THICKNESS);
    assert_eq!(
        refused("box-with-lid", json!({"inner_depth": 3, "clearance": 0.3})),
        ["box-with-lid.no_room_for_lip"]
    );

    // A tube whose hole leaves no wall; only a tube is checked.
    let tube = json!({"shape": "tube", "outer_diameter": 10, "inner_diameter": 9});
    assert_eq!(
        keys(&check("basic-shape", tube)),
        ["basic-shape.hole_too_wide"]
    );
    let hidden = json!({"shape": "box", "outer_diameter": 10, "inner_diameter": 9});
    assert_eq!(check("basic-shape", hidden), Vec::new());
}

#[test]
fn sizes_out_of_range_are_findings_not_clamps() {
    for (id, values, key) in [
        ("spacer", json!({"height": 0}), "values.below_minimum"),
        ("block", json!({"width": 1200}), "values.above_maximum"),
        (
            "basic-shape",
            json!({"shape": "cone", "top_diameter": -1}),
            "values.below_minimum",
        ),
    ] {
        assert_eq!(refused(id, values.clone()), [key], "{id} {values}");
    }
}

#[test]
fn measured_sizes_build_without_a_step() {
    let built = build(
        "block",
        json!({"width": 37.274, "depth": 12.03, "height": 3.3333}),
    )
    .unwrap();
    let size = built.parts.stats().bounds.unwrap().size();
    assert!((size[0] - 37.274).abs() < 1e-4);
}

/// `cargo test --release -p sampo3d-catalog --test parts -- --ignored --nocapture timing`
/// The plan's bar for these is 100 ms on an A17 Pro, check and build together.
#[test]
#[ignore]
fn timing_part_builds() {
    use std::time::Instant;
    let registry = registry();
    let cx = Context::default();
    for (id, values) in [
        ("spacer", json!({})),
        ("round-holder", json!({})),
        ("box-with-lid", json!({})),
        ("block", json!({})),
        ("basic-shape", json!({"shape": "tube"})),
        ("basic-shape", json!({"shape": "cone", "top_diameter": 10})),
    ] {
        let mut times = Vec::new();
        for _ in 0..9 {
            let start = Instant::now();
            let built = registry.build(id, &values, &cx).unwrap();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            assert!(built.parts.stats().watertight);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{id} {values}: build (check included) min {:.2} ms, median {:.2} ms, max {:.2} ms",
            times[0], times[4], times[8]
        );
    }
}
