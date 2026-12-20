// SPDX-License-Identifier: MPL-2.0
//! The test generator's committed manifest matches its code (the shipped generators' are
//! `sampo3d-catalog`'s). `UPDATE_MANIFESTS=1 cargo test` rewrites it.

mod common;

use std::path::Path;

use sampo3d_generators::to_canonical_json;
use serde_json::Value;

fn check_dir(manifests: Vec<Value>, dir: &Path) {
    let update = std::env::var("UPDATE_MANIFESTS").is_ok_and(|v| v == "1");
    let mut problems = Vec::new();
    let mut ids = Vec::new();
    for manifest in manifests {
        let id = manifest["id"].as_str().expect("an id").to_owned();
        let path = dir.join(format!("{id}.json"));
        let text = to_canonical_json(&manifest);
        if update {
            std::fs::create_dir_all(dir).expect("the manifests folder");
            std::fs::write(&path, &text).expect("a manifest written");
        } else {
            match std::fs::read_to_string(&path) {
                Ok(committed) if committed == text => {}
                Ok(_) => problems.push(format!("{} differs from the code", path.display())),
                Err(_) => problems.push(format!("{} is missing", path.display())),
            }
        }
        ids.push(id);
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if path.extension().is_some_and(|e| e == "json") && !ids.iter().any(|i| i == stem) {
                if update {
                    std::fs::remove_file(&path).expect("a stale manifest removed");
                } else {
                    problems.push(format!("{} has no generator", path.display()));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{}\nRun `UPDATE_MANIFESTS=1 cargo test -p sampo3d-generators` and commit the result.",
        problems.join("\n")
    );
}

#[test]
fn test_generator_manifest_matches_its_fixture() {
    let registry = common::registry();
    assert_eq!(registry.lint(), Vec::<String>::new());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/manifests");
    check_dir(registry.all(), &dir);
}

#[test]
fn canonical_json_is_stable() {
    let manifest = common::manifest();
    let text = to_canonical_json(&manifest);
    assert!(text.ends_with("}\n"));
    let reparsed: Value = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(reparsed, manifest);
    assert_eq!(to_canonical_json(&reparsed), text);
}
