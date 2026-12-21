// SPDX-License-Identifier: MPL-2.0
//! The committed manifests match the code, and keep forge's format-2 rules.
//! `UPDATE_MANIFESTS=1 cargo test -p sampo3d-catalog` rewrites them.

use std::path::Path;

use sampo3d_catalog::registry;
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
        "{}\nRun `UPDATE_MANIFESTS=1 cargo test -p sampo3d-catalog` and commit the result.",
        problems.join("\n")
    );
}

#[test]
fn shipped_manifests_are_committed() {
    let registry = registry();
    assert_eq!(registry.lint(), Vec::<String>::new());
    assert_eq!(
        registry.ids(),
        [
            "text-keychain",
            "name-plate",
            "spacer",
            "round-holder",
            "box-with-lid",
            "block",
            "basic-shape"
        ]
    );
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("manifests");
    check_dir(registry.all(), &dir);
}

/// The parts of forge's `spec/generator.schema.json` (format 2) a manifest can get wrong.
#[test]
fn manifests_keep_the_format_2_rules() {
    const TOP: [&str; 11] = [
        "format", "id", "version", "core", "title", "summary", "category", "keywords", "settings",
        "form", "outputs",
    ];
    const SETTING_KEYS: [&str; 22] = [
        "type",
        "enum",
        "x-enum-titles",
        "title",
        "description",
        "default",
        "minimum",
        "maximum",
        "exclusiveMinimum",
        "exclusiveMaximum",
        "multipleOf",
        "minLength",
        "maxLength",
        "pattern",
        "x-unit",
        "x-kind",
        "x-default-from",
        "x-visible-when",
        "x-group",
        "x-advanced",
        "description",
        "title",
    ];
    for m in registry().all() {
        let id = m["id"].as_str().unwrap();
        for key in TOP {
            assert!(m.get(key).is_some(), "{id}: no {key}");
        }
        assert_eq!(m["format"], 2);
        let category = m["category"].as_str().unwrap();
        assert!(
            [
                "text",
                "storage",
                "organizers",
                "image",
                "household",
                "tabletop",
                "calibration",
                "parts",
                "shapes"
            ]
            .contains(&category),
            "{id}: category {category}"
        );
        assert!(m["summary"].as_str().unwrap().len() <= 200);
        let settings = &m["settings"];
        assert_eq!(settings["type"], "object");
        assert_eq!(settings["additionalProperties"], false);
        let groups: Vec<&str> = m["form"]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["id"].as_str().unwrap())
            .collect();
        for (name, s) in settings["properties"].as_object().unwrap() {
            let s = s.as_object().unwrap();
            for key in s.keys() {
                assert!(SETTING_KEYS.contains(&key.as_str()), "{id}.{name}: {key}");
            }
            assert!(s["title"].as_str().unwrap().len() <= 40, "{id}.{name}");
            if let Some(d) = s.get("description") {
                assert!(d.as_str().unwrap().len() <= 200, "{id}.{name}");
            }
            assert!(
                s.contains_key("type") != s.contains_key("enum"),
                "{id}.{name}: type or enum"
            );
            if s.contains_key("x-unit") {
                assert_eq!(s["type"], "number", "{id}.{name}");
                assert!(["mm", "deg", "percent"].contains(&s["x-unit"].as_str().unwrap()));
            }
            if s.get("type").is_some_and(|t| t == "string") {
                assert!(s["maxLength"].as_u64().unwrap() <= 200, "{id}.{name}");
            }
            if let Some(kind) = s.get("x-kind") {
                assert_eq!(kind, "font");
                assert_eq!(s["type"], "string", "{id}.{name}");
            }
            if let Some(options) = s.get("enum") {
                let options = options.as_array().unwrap();
                assert_eq!(options.len(), s["x-enum-titles"].as_array().unwrap().len());
                for o in options {
                    let o = o.as_str().unwrap();
                    assert!(
                        o.chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                        "{id}.{name}: {o}"
                    );
                }
            }
            let group = s["x-group"].as_str().unwrap();
            assert!(groups.contains(&group), "{id}.{name}: group {group}");
        }
    }
}
