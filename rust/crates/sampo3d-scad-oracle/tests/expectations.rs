// SPDX-License-Identifier: MPL-2.0
//! The committed oracle expectations (`spec/scad/expectations/`, docs/scad/oracle.md) parse, name
//! the OpenSCAD release they came from, and cover exactly the files the oracle renders: every
//! probe, every fixture and every corpus entry with `render = true`, each at the SHA-256 it has
//! now. After changing one of those files, run the oracle job and commit its expectations with
//! `scripts/scad-oracle-expectations.py`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("can't read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} isn't JSON: {e}", path.display()))
}

fn sha256_hex(path: &Path) -> String {
    let bytes =
        std::fs::read(path).unwrap_or_else(|e| panic!("can't read {}: {e}", path.display()));
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        hex.push(char::from(HEX[usize::from(b >> 4)]));
        hex.push(char::from(HEX[usize::from(b & 0xf)]));
    }
    hex
}

/// Our own `.scad` files in a folder, as the runner names them, with their SHA-256.
fn our_files(folder: &str, prefix: &str) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = std::fs::read_dir(root().join(folder))
        .expect("the folder exists")
        .map(|e| e.expect("a readable entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "scad"))
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('_'))
        })
        .map(|p| {
            let stem = p
                .file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            (format!("{prefix}/{stem}"), sha256_hex(&p))
        })
        .collect();
    files.sort();
    files
}

/// The manifest's rendered entries and their SHA-256. The manifest is our own TOML, one
/// `key = value` per line in each `[[file]]` table, so reading those lines is enough here.
fn corpus_files() -> Vec<(String, String, Option<String>)> {
    let text = std::fs::read_to_string(root().join("spec/scad/corpus.toml")).expect("the manifest");
    let mut files = Vec::new();
    for table in text.split("[[file]]").skip(1) {
        let table = table.split("[[").next().unwrap_or(table);
        let value = |key: &str| {
            table.lines().find_map(|line| {
                let (k, v) = line.split_once('=')?;
                (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
            })
        };
        if value("render").as_deref() == Some("true") {
            let id = value("id").expect("every entry has an id");
            let sha = value("sha256").expect("every entry has a SHA-256");
            // A driver is rendered in the source's place, so its version counts too.
            let driver = value("driver").map(|d| sha256_hex(&root().join(d)));
            files.push((format!("corpus/{id}"), sha, driver));
        }
    }
    files
}

#[test]
fn the_expectations_name_the_openscad_release_they_came_from() {
    let header = read_json(&root().join("spec/scad/expectations/oracle.json"));
    let openscad = &header["openscad"];
    assert!(
        openscad["version"]
            .as_str()
            .is_some_and(|v| v.contains("2026.11"))
    );
    assert_eq!(openscad["backend"], "Manifold");
    let sha = openscad["sha256"].as_str().expect("the release's SHA-256");
    assert!(sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn every_probe_fixture_and_rendered_corpus_file_has_current_expectations() {
    let folder = root().join("spec/scad/expectations");
    let mut wanted: Vec<(String, String, Option<String>)> = our_files("spec/scad/probe", "probe")
        .into_iter()
        .chain(our_files("spec/scad/fixtures", "fixture"))
        .map(|(id, sha)| (id, sha, None))
        .collect();
    wanted.extend(corpus_files());
    assert!(
        wanted.len() > 60,
        "found only {} files to expect",
        wanted.len()
    );

    let mut problems = Vec::new();
    for (id, sha, driver) in &wanted {
        let path = folder.join(format!("{id}.json"));
        if !path.is_file() {
            problems.push(format!("{id}: no expectations"));
            continue;
        }
        let entry = read_json(&path);
        if entry["id"] != id.as_str() {
            problems.push(format!("{id}: the file says it's {}", entry["id"]));
        }
        let driver_current = driver
            .as_ref()
            .is_none_or(|d| entry["driver_sha256"] == d.as_str());
        if entry["source_sha256"] != sha.as_str() || !driver_current {
            problems.push(format!(
                "{id}: expectations are for another version of the file; rerun the oracle"
            ));
        }
        for key in ["echo", "warnings", "errors"] {
            if !entry[key]
                .as_array()
                .is_some_and(|lines| lines.iter().all(Value::is_string))
            {
                problems.push(format!("{id}: {key} isn't a list of lines"));
            }
        }
        let rendered = entry["exit_code"] == 0 && entry["rendered_as"] == "geometry";
        if rendered {
            let measure = &entry["measure"];
            let numbers = ["volume", "surface"]
                .iter()
                .all(|k| measure[k].as_f64().is_some_and(f64::is_finite));
            if !numbers || measure["pieces"].as_u64().is_none() || measure["bounds"].is_null() {
                problems.push(format!("{id}: rendered, but its measures are missing"));
            }
        }
    }

    let expected: BTreeSet<String> = wanted.into_iter().map(|(id, _, _)| id).collect();
    for group in ["probe", "fixture", "corpus"] {
        for file in std::fs::read_dir(folder.join(group)).expect("the group's folder") {
            let path = file.expect("a readable entry").path();
            let id = format!(
                "{group}/{}",
                path.file_stem().expect("a name").to_string_lossy()
            );
            if !expected.contains(&id) {
                problems.push(format!(
                    "{id}: expectations for a file the oracle no longer renders"
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
