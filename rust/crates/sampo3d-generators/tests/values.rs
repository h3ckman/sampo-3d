// SPDX-License-Identifier: MPL-2.0
//! Values in, checked values or findings out.

mod common;

use common::{Corner, TestBox};
use sampo3d_generators::{Context, Finding, Generator, Printer, Severity};
use serde_json::{Value, json};

fn keys(findings: &[Finding]) -> Vec<(&str, Vec<&str>)> {
    findings
        .iter()
        .map(|f| {
            (
                f.key.as_str(),
                f.settings.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

fn errors(values: Value) -> Vec<Finding> {
    let findings = TestBox::from_values(&values, &Context::default()).expect_err("errors");
    assert!(findings.iter().all(|f| f.severity == Severity::Error));
    findings
}

fn with_clearance(clearance: f64) -> Context {
    Context::new(
        Printer {
            fit_clearance: Some(clearance),
            ..Printer::default()
        },
        Default::default(),
    )
}

#[test]
fn defaults_fill_missing_values() {
    let b = TestBox::from_values(&json!({}), &Context::default()).unwrap();
    assert_eq!(b.width, 20.0);
    assert_eq!(b.depth, 10.0);
    assert_eq!(b.height, 5.0);
    assert_eq!(b.copies, 1);
    assert_eq!(b.label, "Box");
    assert_eq!(b.corner, Corner::Square);
    assert!(!b.engrave);
    assert_eq!(b.clearance, 0.2);
    let null = TestBox::from_values(&Value::Null, &Context::default()).unwrap();
    assert_eq!(null, b);
}

#[test]
fn given_values_are_read() {
    let b = TestBox::from_values(
        &json!({"width": 30.5, "copies": 3, "label": "Mia", "corner": "chamfer", "engrave": true, "tilt": -10}),
        &Context::default(),
    )
    .unwrap();
    assert_eq!(b.width, 30.5);
    assert_eq!(b.copies, 3);
    assert_eq!(b.label, "Mia");
    assert_eq!(b.corner, Corner::Chamfered);
    assert!(b.engrave);
    assert_eq!(b.tilt, -10.0);
}

#[test]
fn values_round_trip() {
    let b = TestBox::from_values(
        &json!({"corner": "rounded", "copies": 2.0}),
        &Context::default(),
    )
    .unwrap();
    let values = b.to_values();
    assert_eq!(values["corner"], "rounded");
    assert_eq!(values["copies"], 2);
    assert_eq!(values.as_object().unwrap().len(), TestBox::settings().len());
    assert_eq!(
        TestBox::from_values(&values, &Context::default()).unwrap(),
        b
    );
}

#[test]
fn default_from_takes_the_context_value() {
    let b = TestBox::from_values(&json!({}), &with_clearance(0.35)).unwrap();
    assert_eq!(b.clearance, 0.35);
    // A given value wins over the context.
    let b = TestBox::from_values(&json!({"clearance": 0.1}), &with_clearance(0.35)).unwrap();
    assert_eq!(b.clearance, 0.1);
    // A context value outside the setting's range falls back to the default.
    let b = TestBox::from_values(&json!({}), &with_clearance(3.0)).unwrap();
    assert_eq!(b.clearance, 0.2);
}

#[test]
fn context_reads_from_json() {
    let cx = Context::from_json(&json!({
        "printer": {"bed": {"width": 220, "depth": 220, "height": 250}, "fit_clearance": 0.15},
        "preferences": {"material": "PETG"},
        "future": 1
    }))
    .unwrap();
    assert_eq!(cx.printer.fit_clearance, Some(0.15));
    assert_eq!(cx.preferences.material.as_deref(), Some("PETG"));
    assert_eq!(cx.printer.bed.unwrap().height, 250.0);
    assert!(Context::from_json(&Value::Null).is_ok());
    assert!(Context::from_json(&json!({"printer": {"nozzle": "wide"}})).is_err());
}

#[test]
fn range_errors() {
    let f = errors(json!({"width": 0.5, "depth": 500, "copies": 9}));
    assert_eq!(
        keys(&f),
        vec![
            ("values.below_minimum", vec!["width"]),
            ("values.above_maximum", vec!["depth"]),
            ("values.above_maximum", vec!["copies"]),
        ]
    );
    assert_eq!(f[0].arguments["minimum"], 1.0);
    assert_eq!(f[1].arguments["maximum"], 200.0);
}

#[test]
fn step_errors() {
    assert_eq!(
        keys(&errors(json!({"width": 20.3}))),
        vec![("values.off_step", vec!["width"])]
    );
    assert!(TestBox::from_values(&json!({"width": 20.5}), &Context::default()).is_ok());
}

#[test]
fn integer_type_limits() {
    assert_eq!(
        keys(&errors(json!({"copies": 1.5}))),
        vec![("values.wrong_type", vec!["copies"])]
    );
    assert_eq!(
        keys(&errors(json!({"copies": -1}))),
        vec![("values.below_minimum", vec!["copies"])]
    );
}

#[test]
fn length_errors() {
    assert_eq!(
        keys(&errors(json!({"label": ""}))),
        vec![("values.too_short", vec!["label"])]
    );
    assert_eq!(
        keys(&errors(json!({"label": "thirteen char"}))),
        vec![("values.too_long", vec!["label"])]
    );
    // Characters, not bytes.
    assert!(TestBox::from_values(&json!({"label": "ÅÅÅÅÅÅÅÅÅÅÅÅ"}), &Context::default()).is_ok());
    // A string without its own length still stops at 200.
    let long = "x".repeat(201);
    let f = errors(json!({ "font": long }));
    assert_eq!(keys(&f), vec![("values.too_long", vec!["font"])]);
    assert_eq!(f[0].arguments["maximum"], 200);
}

#[test]
fn type_errors() {
    let f = errors(
        json!({"width": "wide", "engrave": 1, "label": 3, "corner": "oval", "height": null}),
    );
    assert_eq!(
        keys(&f),
        vec![
            ("values.wrong_type", vec!["width"]),
            ("values.wrong_type", vec!["height"]),
            ("values.wrong_type", vec!["label"]),
            ("values.not_an_option", vec!["corner"]),
            ("values.wrong_type", vec!["engrave"]),
        ]
    );
    assert_eq!(f[0].arguments["expected"], "number");
    assert_eq!(
        f[3].arguments["options"],
        json!(["square", "rounded", "chamfer"])
    );
}

#[test]
fn unknown_keys_and_non_objects() {
    assert_eq!(
        keys(&errors(json!({"wdith": 20, "colour": "red"}))),
        vec![
            ("values.unknown_setting", vec!["colour"]),
            ("values.unknown_setting", vec!["wdith"]),
        ]
    );
    for bad in [json!([]), json!(3), json!("box"), json!(true)] {
        assert_eq!(keys(&errors(bad)), vec![("values.not_object", vec![])]);
    }
}

#[test]
fn manifest_has_the_standard_shape() {
    let m = TestBox::manifest();
    assert_eq!(m["format"], 2);
    assert_eq!(m["id"], "test-box");
    assert_eq!(m["version"], 1);
    assert_eq!(m["core"], "1.0");
    assert_eq!(
        m["summary"],
        "Boxes in a row, for the generator framework's tests."
    );
    assert_eq!(m["keywords"], json!(["box", "test"]));
    let s = &m["settings"];
    assert_eq!(s["type"], "object");
    assert_eq!(s["additionalProperties"], false);
    assert_eq!(s["required"], json!(["width"]));
    let width = &s["properties"]["width"];
    assert_eq!(
        width,
        &json!({
            "type": "number", "title": "Width", "description": "Width of each box.",
            "default": 20.0, "minimum": 1.0, "maximum": 200.0, "multipleOf": 0.5,
            "x-unit": "mm", "x-group": "size"
        })
    );
    assert_eq!(s["properties"]["height"]["default"], json!(5.0));
    assert_eq!(s["properties"]["copies"]["type"], "integer");
    assert_eq!(s["properties"]["label"]["minLength"], 1);
    assert_eq!(s["properties"]["label"]["maxLength"], 12);
    assert_eq!(s["properties"]["font"]["x-kind"], "font");
    assert_eq!(s["properties"]["font"]["maxLength"], 200);
    assert_eq!(s["properties"]["corner_size"]["title"], "Corner Size");
    let corner = &s["properties"]["corner"];
    assert_eq!(corner["enum"], json!(["square", "rounded", "chamfer"]));
    assert_eq!(corner["x-enum-titles"], json!(["Square", "Round", "Cut"]));
    assert!(corner.get("type").is_none());
    let clearance = &s["properties"]["clearance"];
    assert_eq!(clearance["x-default-from"], "printer.fit_clearance");
    assert_eq!(clearance["x-advanced"], true);
    assert!(s["properties"]["width"].get("x-advanced").is_none());
    assert_eq!(
        m["form"]["groups"],
        json!([
            {"id": "size", "title": "Size"},
            {"id": "label", "title": "Label"},
            {"id": "fit", "title": "Fit", "advanced": true}
        ])
    );
    assert_eq!(
        m["outputs"],
        json!([{"id": "boxes", "title": "{label} Boxes"}])
    );
    assert_eq!(
        m["printing"],
        json!({"orientation": "flat", "colorChanges": "none"})
    );
    assert_eq!(
        m["presets"][0]["values"],
        json!({"width": 10, "depth": 10, "height": 10})
    );
}

#[test]
fn enum_titles_come_from_the_enum_without_an_override() {
    use sampo3d_generators::{EnumOption, SettingType, SettingValue};
    assert_eq!(
        Corner::setting_type(),
        SettingType::Enum(vec![
            EnumOption {
                value: "square",
                title: "Square"
            },
            EnumOption {
                value: "rounded",
                title: "Rounded"
            },
            EnumOption {
                value: "chamfer",
                title: "Cut Corner"
            },
        ])
    );
}

#[test]
fn visible_when_fragments() {
    let m = TestBox::manifest();
    let p = &m["settings"]["properties"];
    assert_eq!(
        p["radius"]["x-visible-when"],
        json!({"properties": {"corner": {"const": "rounded"}}})
    );
    assert_eq!(
        p["corner_size"]["x-visible-when"],
        json!({"properties": {"corner": {"not": {"const": "square"}}}})
    );
    assert_eq!(
        p["engrave_depth"]["x-visible-when"],
        json!({"properties": {"engrave": {"const": true}}})
    );
    let specs = TestBox::settings();
    let radius = specs.iter().find(|s| s.id == "radius").unwrap();
    let values = TestBox::from_values(&json!({"corner": "rounded"}), &Context::default())
        .unwrap()
        .to_values();
    assert!(
        radius
            .visible_when
            .as_ref()
            .unwrap()
            .matches(values.as_object().unwrap())
    );
    let values = TestBox::default_values();
    assert!(
        !radius
            .visible_when
            .as_ref()
            .unwrap()
            .matches(values.as_object().unwrap())
    );
}

trait DefaultValues {
    fn default_values() -> Value;
}

impl DefaultValues for TestBox {
    fn default_values() -> Value {
        TestBox::from_values(&json!({}), &Context::default())
            .unwrap()
            .to_values()
    }
}

#[test]
fn f32_settings_round_trip() {
    let cx = Context::default();
    for (given, expected) in [
        (json!({}), 0.8),
        (json!({"wall": 2.2}), 2.2),
        (json!({"wall": 1.3}), 1.3),
    ] {
        let b = TestBox::from_values(&given, &cx).unwrap();
        let values = b.to_values();
        assert_eq!(values["wall"], json!(expected), "{given}");
        assert_eq!(TestBox::from_values(&values, &cx).unwrap(), b);
    }
    assert_eq!(
        TestBox::manifest()["settings"]["properties"]["wall"]["default"],
        json!(0.8)
    );
    assert_eq!(
        keys(&errors(json!({"wall": 2.3}))),
        vec![("values.above_maximum", vec!["wall"])]
    );
}

#[test]
fn type_limits_reach_the_schema() {
    use sampo3d_generators::manifest::setting_schema;
    use sampo3d_generators::{SettingSpec, SettingValue};
    let holes = &TestBox::manifest()["settings"]["properties"]["holes"];
    assert_eq!(holes["minimum"], 0);
    assert_eq!(holes["maximum"], 255);
    assert_eq!(
        keys(&errors(json!({"holes": 256}))),
        vec![("values.above_maximum", vec!["holes"])]
    );
    // An explicit range inside the type's limits wins.
    let copies = &TestBox::manifest()["settings"]["properties"]["copies"];
    assert_eq!(
        (copies["minimum"].clone(), copies["maximum"].clone()),
        (json!(1), json!(8))
    );
    // f32 without a range: its finite limits; f64 without one: none.
    let f32_spec = SettingSpec::new("x", "X", f32::setting_type());
    assert_eq!(setting_schema(&f32_spec)["maximum"], json!(f32::MAX as f64));
    let f64_spec = SettingSpec::new("x", "X", f64::setting_type());
    assert!(setting_schema(&f64_spec).get("maximum").is_none());
}
