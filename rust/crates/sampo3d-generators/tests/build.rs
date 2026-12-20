// SPDX-License-Identifier: MPL-2.0
//! The registry checks and builds.

mod common;

use common::TestBox;
use sampo3d_generators::{
    Bed, Build, BuildError, CancelFlag, Context, Generator, Printer, Severity,
};
use serde_json::json;

#[test]
fn registry_lists_manifests() {
    let registry = common::registry();
    assert_eq!(registry.ids(), vec!["test-box"]);
    assert_eq!(registry.all(), vec![TestBox::manifest()]);
    assert_eq!(registry.manifest("test-box"), Some(TestBox::manifest()));
    assert_eq!(registry.manifest("nope"), None);
}

#[test]
fn duplicate_ids_are_refused() {
    let mut registry = common::registry();
    assert!(registry.register::<TestBox>().is_err());
    assert_eq!(registry.ids().len(), 1);
}

#[test]
fn build_returns_a_watertight_part_with_the_right_volume() {
    let registry = common::registry();
    let built = registry
        .build(
            "test-box",
            &json!({"width": 20, "depth": 10, "height": 5, "copies": 3}),
            &Context::default(),
        )
        .unwrap();
    assert_eq!(built.parts.len(), 1);
    let part = built.parts.get("boxes").unwrap();
    let stats = part.stats();
    assert!(stats.watertight);
    assert!((stats.volume - 3000.0).abs() < 1e-6);
    assert_eq!(stats.pieces, 3);
    let bounds = stats.bounds.unwrap();
    assert_eq!(bounds.min, [0.0, 0.0, 0.0]);
    assert_eq!(bounds.max, [70.0, 10.0, 5.0]);
    assert_eq!(built.parts.stats(), stats);
    assert!(built.findings.is_empty());
    assert_eq!(built.values["copies"], 3);
    assert_eq!(built.values["label"], "Box");
}

#[test]
fn check_errors_stop_the_build() {
    let registry = common::registry();
    let values = json!({"corner": "rounded", "radius": 5.0, "depth": 8});
    let findings = registry.check("test-box", &values, &Context::default());
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].key, "test-box.radius_too_large");
    assert_eq!(findings[0].settings, vec!["radius", "width", "depth"]);
    match registry.build("test-box", &values, &Context::default()) {
        Err(BuildError::Invalid { findings }) => {
            assert_eq!(findings[0].key, "test-box.radius_too_large")
        }
        other => panic!("expected invalid, got {other:?}"),
    }
}

#[test]
fn value_errors_stop_the_build_and_skip_the_check() {
    let registry = common::registry();
    let values = json!({"width": -1, "corner": "rounded", "radius": 5.0});
    let findings = registry.check("test-box", &values, &Context::default());
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].key, "values.below_minimum");
    assert!(matches!(
        registry.build("test-box", &values, &Context::default()),
        Err(BuildError::Invalid { .. })
    ));
    assert!(
        registry
            .resolve("test-box", &values, &Context::default())
            .is_err()
    );
}

#[test]
fn warnings_travel_with_the_parts() {
    let registry = common::registry();
    let built = registry
        .build("test-box", &json!({"clearance": 0.8}), &Context::default())
        .unwrap();
    assert_eq!(built.findings.len(), 1);
    assert_eq!(built.findings[0].severity, Severity::Warning);
    assert_eq!(built.findings[0].key, "test-box.loose_fit");
}

#[test]
fn parts_larger_than_the_bed_warn() {
    let registry = common::registry();
    let cx = Context::new(
        Printer {
            bed: Some(Bed {
                width: 200.0,
                depth: 100.0,
                height: 100.0,
            }),
            ..Printer::default()
        },
        Default::default(),
    );
    let small = registry.build("test-box", &json!({}), &cx).unwrap();
    assert!(small.findings.is_empty());
    // 20 × 150 fits the 200 × 100 bed turned; 150 × 150 doesn't fit either way.
    let turned = registry
        .build("test-box", &json!({"width": 20, "depth": 150}), &cx)
        .unwrap();
    assert!(turned.findings.is_empty());
    let large = registry
        .build("test-box", &json!({"width": 150, "depth": 150}), &cx)
        .unwrap();
    assert_eq!(large.findings[0].key, "parts.larger_than_bed");
    assert_eq!(large.findings[0].severity, Severity::Warning);
}

#[test]
fn unknown_generator() {
    let registry = common::registry();
    let findings = registry.check("nope", &json!({}), &Context::default());
    assert_eq!(findings[0].key, "generator.unknown");
    assert_eq!(findings[0].arguments["id"], "nope");
    assert_eq!(
        registry.build("nope", &json!({}), &Context::default()),
        Err(BuildError::UnknownGenerator { id: "nope".into() })
    );
}

#[test]
fn cancellation_stops_a_build() {
    let flag = CancelFlag::new();
    let cx = Context::default().with_cancel(flag.clone());
    let registry = common::registry();
    assert!(registry.build("test-box", &json!({}), &cx).is_ok());
    flag.cancel();
    assert!(cx.is_cancelled());
    assert_eq!(
        registry.build("test-box", &json!({"copies": 8}), &cx),
        Err(BuildError::Cancelled)
    );
    // The generator itself polls the flag between steps.
    let generator = TestBox::from_values(&json!({"copies": 8}), &Context::default()).unwrap();
    assert_eq!(generator.build(&cx), Err(BuildError::Cancelled));
}

#[test]
fn findings_and_errors_serialize_for_the_ffi() {
    let registry = common::registry();
    let findings = registry.check("test-box", &json!({"width": "wide"}), &Context::default());
    assert_eq!(
        serde_json::to_value(&findings).unwrap(),
        json!([{
            "severity": "error", "key": "values.wrong_type",
            "arguments": {"expected": "number"}, "settings": ["width"]
        }])
    );
    assert_eq!(
        serde_json::to_value(BuildError::Cancelled).unwrap(),
        json!({"error": "cancelled"})
    );
}
