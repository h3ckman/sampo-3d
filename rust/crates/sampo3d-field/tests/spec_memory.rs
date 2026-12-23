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

/// Every file under `spec/memory/devices`, by run folder, sorted.
fn device_runs() -> Vec<(String, Vec<PathBuf>)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../spec/memory/devices");
    let mut runs: Vec<(String, Vec<PathBuf>)> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .map(|dir| {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .collect();
            files.sort();
            (
                dir.file_name().unwrap().to_string_lossy().into_owned(),
                files,
            )
        })
        .collect();
    runs.sort();
    runs
}

fn read_json(path: &PathBuf) -> serde_json::Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The devices' measured profiles (h3ckman/sampo-3d#81): each validates, its name says what it
/// is, and its run file and probe log agree with it.
#[test]
fn every_device_profile_is_valid_and_consistent() {
    let runs = device_runs();
    assert!(!runs.is_empty(), "no device runs under spec/memory/devices");
    let validator = validator();
    for (run, files) in runs {
        let named = |suffix: &str| {
            let found: Vec<&PathBuf> = files
                .iter()
                .filter(|p| p.to_string_lossy().ends_with(suffix))
                .collect();
            assert_eq!(
                found.len(),
                1,
                "{run}: one {suffix} expected, found {found:?}"
            );
            found[0].clone()
        };
        let profile_path = named(".device-profile.json");
        let profile = read_json(&profile_path);
        let errors: Vec<String> = validator
            .iter_errors(&profile)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{run}: {errors:?}");

        // The name: <date>-<model>-<os><version>-entitlement-<on|off>.
        let device = &profile["device"];
        let expected = format!(
            "{}-{}-{}{}-entitlement-{}.device-profile.json",
            &profile["measuredAt"].as_str().unwrap()[..10],
            device["model"].as_str().unwrap(),
            device["os"].as_str().unwrap().to_lowercase(),
            device["osVersion"].as_str().unwrap(),
            if profile["increasedMemoryLimit"].as_bool().unwrap() {
                "on"
            } else {
                "off"
            },
        );
        assert_eq!(
            profile_path.file_name().unwrap().to_string_lossy(),
            expected,
            "{run}"
        );
        assert_eq!(
            device["runtime"], "device",
            "{run}: only devices belong here"
        );

        // The run file states the same limit and launch figures.
        let file = read_json(&named(".run.json"));
        assert_eq!(file["schema"], 1, "{run}");
        let measures = &file["benchmarks"][0]["measures"];
        let limit = &profile["limit"];
        assert_eq!(
            measures["lastFootprint"], limit["lastFootprintBytes"],
            "{run}"
        );
        assert_eq!(measures["ended"], limit["ended"], "{run}");
        assert_eq!(
            measures["footprintAtLaunch"], profile["launch"]["footprintBytes"],
            "{run}"
        );
        assert_eq!(
            measures["availableAtLaunch"], profile["launch"]["availableBytes"],
            "{run}"
        );

        // The probe log's last step is the profile's limit, and its step count matches.
        let log = std::fs::read_to_string(named("probe.log")).unwrap();
        let steps: Vec<serde_json::Value> = log
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .filter(|l| l["kind"] == "step")
            .collect();
        assert_eq!(
            steps.len() as u64,
            limit["steps"].as_u64().unwrap(),
            "{run}"
        );
        assert_eq!(
            steps.last().unwrap()["footprint"],
            limit["lastFootprintBytes"],
            "{run}"
        );
    }
}
