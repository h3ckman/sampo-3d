// SPDX-License-Identifier: MPL-2.0
//! The memory probe's device profile (spec/memory, h3ckman/sampo-3d#81): every example is valid
//! against its schema, and the schema refuses what a reader would. It lives here because this
//! crate already carries the JSON Schema validator as a dev-dependency.

use std::path::PathBuf;

fn spec(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../spec/memory")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

fn validator() -> jsonschema::Validator {
    jsonschema::draft202012::new(&spec("device-profile.schema.json")).expect("a valid schema")
}

#[test]
fn every_device_profile_example_matches_the_schema() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../spec/memory/examples");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let validator = validator();
    for name in names {
        let example = spec(&format!("examples/{name}"));
        let errors: Vec<String> = validator
            .iter_errors(&example)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
}

#[test]
fn the_schema_refuses_what_a_reader_refuses() {
    let validator = validator();
    let mut newer = spec("examples/device-profile-illustrative.json");
    newer["version"] = 2.into();
    assert!(!validator.is_valid(&newer));
    let mut unknown = spec("examples/device-profile-illustrative.json");
    unknown["limit"]["guess"] = 1.into();
    assert!(!validator.is_valid(&unknown));
    // wgpu's section is its numbers or why they weren't read, never both.
    let mut both = spec("examples/device-profile-illustrative.json");
    both["gpu"]["wgpu"]["notMeasured"] = "no".into();
    assert!(!validator.is_valid(&both));
    let mut ended = spec("examples/device-profile-illustrative.json");
    ended["limit"]["ended"] = "crashed".into();
    assert!(!validator.is_valid(&ended));
}
