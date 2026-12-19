// SPDX-License-Identifier: MPL-2.0
//! The text generators' conformance vectors (forge `spec/generator-vectors.schema.json`): each
//! case's values and the volume, bounds and pieces the core builds from them. Every platform's
//! build of the core must reproduce them within the file's tolerance (volume 0.1%, bounds 1 µm,
//! the same pieces). `UPDATE_VECTORS=1 cargo test -p viewportkit-catalog --test vectors` rebuilds
//! them from the cases below.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use viewportkit_catalog::{Keychain, NamePlate, registry};
use viewportkit_generators::{Context, Generator, to_canonical_json};

struct Case {
    id: &'static str,
    note: &'static str,
    values: Value,
}

fn cases(generator: &str) -> Vec<Case> {
    match generator {
        "text-keychain" => vec![
            Case {
                id: "default",
                note: "Every default: Thingforge in Fredoka Bold, ring on the left",
                values: json!({}),
            },
            Case {
                id: "script-emma",
                note: "A joined script: Emma in Pacifico is one piece",
                values: json!({"text": "Emma", "font": "pacifico"}),
            },
            Case {
                id: "long-name",
                note: "The longest text (24 characters), two spaces bridged",
                values: json!({"text": "Thingforge Makers Guild!", "letter_height": 10}),
            },
            Case {
                id: "no-ring",
                note: "No ring hole: the plate alone",
                values: json!({"text": "Mia", "ring_side": "none", "border": 3.5}),
            },
        ],
        "name-plate" => vec![
            Case {
                id: "default",
                note: "Every default: Thingforge raised on a rounded plate",
                values: json!({}),
            },
            Case {
                id: "script-emma",
                note: "A joined script on an oval: Emma in Pacifico",
                values: json!({"text": "Emma", "font": "pacifico", "shape": "oval"}),
            },
            Case {
                id: "long-text",
                note: "The longest text (40 characters) on a pill",
                values: json!({
                    "text": "Thingforge Workshop, Room 204, Floor Two",
                    "letter_height": 12,
                    "shape": "pill"
                }),
            },
            Case {
                id: "follow-letters-cut-in",
                note: "A plate that follows the letters, the text cut in",
                values: json!({
                    "text": "Mia",
                    "shape": "follow_letters",
                    "text_style": "cut_in",
                    "depth": 1.5,
                    "thickness": 4
                }),
            },
        ],
        _ => unreachable!(),
    }
}

/// Every value, so neither defaults nor the context matter.
fn full_values(generator: &str, values: &Value) -> Value {
    let cx = Context::default();
    match generator {
        "text-keychain" => Keychain::from_values(values, &cx).unwrap().to_values(),
        _ => NamePlate::from_values(values, &cx).unwrap().to_values(),
    }
}

fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k
}

fn measure(generator: &str, values: &Value) -> Value {
    let built = registry()
        .build(generator, values, &Context::default())
        .unwrap_or_else(|e| panic!("{generator} {values}: {e}"));
    let stats = built.parts.stats();
    let b = stats.bounds.unwrap();
    let r = |a: [f32; 3]| -> Vec<f64> { a.iter().map(|&x| round(x as f64, 6)).collect() };
    json!({
        "volume": round(stats.volume, 4),
        "bounds": {"min": r(b.min), "max": r(b.max)},
        "pieces": stats.pieces,
    })
}

fn path(generator: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/vectors/{generator}.json"))
}

fn file(generator: &str) -> Value {
    let version = match generator {
        "text-keychain" => Keychain::info().version,
        _ => NamePlate::info().version,
    };
    let cases: Vec<Value> = cases(generator)
        .into_iter()
        .map(|c| {
            let values = full_values(generator, &c.values);
            let expected = measure(generator, &values);
            json!({"id": c.id, "note": c.note, "values": values, "segments": 96, "expected": expected})
        })
        .collect();
    json!({
        "format": 1,
        "generator": generator,
        "version": version,
        "tolerance": {"volume": 0.001, "bounds": 0.001},
        "note": "Measured from ViewportKit's geometry core (viewportkit-catalog) with the bundled fonts, which every platform draws from the same bytes; plate and text as in the generator's code. Round shapes and round offsets are 96-gons.",
        "cases": cases,
    })
}

fn check(generator: &str) {
    let path = path(generator);
    if std::env::var("UPDATE_VECTORS").is_ok_and(|v| v == "1") {
        std::fs::write(&path, to_canonical_json(&file(generator))).expect("vectors written");
        return;
    }
    let text = std::fs::read_to_string(&path).expect("the vectors file");
    let committed: Value = serde_json::from_str(&text).expect("JSON");
    let tolerance = &committed["tolerance"];
    let (tv, tb) = (
        tolerance["volume"].as_f64().unwrap(),
        tolerance["bounds"].as_f64().unwrap(),
    );
    let ids: Vec<&str> = cases(generator).iter().map(|c| c.id).collect();
    let committed_cases = committed["cases"].as_array().unwrap();
    assert_eq!(
        committed_cases
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ids,
        "{generator}: the file's cases differ from the code's; run with UPDATE_VECTORS=1"
    );
    let (mut worst_volume, mut worst_bounds) = (0f64, 0f64);
    for case in committed_cases {
        let id = case["id"].as_str().unwrap();
        let expected = &case["expected"];
        let got = measure(generator, &case["values"]);
        let (ev, gv) = (
            expected["volume"].as_f64().unwrap(),
            got["volume"].as_f64().unwrap(),
        );
        worst_volume = worst_volume.max(((gv - ev) / ev).abs());
        assert!(
            ((gv - ev) / ev).abs() <= tv,
            "{generator}/{id}: volume {gv}, expected {ev}"
        );
        for end in ["min", "max"] {
            for k in 0..3 {
                let e = expected["bounds"][end][k].as_f64().unwrap();
                let g = got["bounds"][end][k].as_f64().unwrap();
                worst_bounds = worst_bounds.max((g - e).abs());
                assert!(
                    (g - e).abs() <= tb,
                    "{generator}/{id}: bounds.{end}[{k}] {g}, expected {e}"
                );
            }
        }
        assert_eq!(got["pieces"], expected["pieces"], "{generator}/{id}");
    }
    // For the CI log: how close this platform's build comes.
    println!(
        "VECTORS {generator}: worst volume difference {worst_volume:e} (relative), bounds {worst_bounds:e} mm"
    );
}

#[test]
fn keychain_vectors_hold() {
    check("text-keychain");
}

#[test]
fn name_plate_vectors_hold() {
    check("name-plate");
}
