// SPDX-License-Identifier: MPL-2.0
//! The move buffer's vectors (`spec/gcode/moves.json`): bytes, what's drawn, colour inputs.

use sampo3d_render::layers::gcode::rules::{self, Drawn};
use sampo3d_render::layers::gcode::{Segment, coloring};
use serde_json::Value;

fn vectors() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../spec/gcode/moves.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("spec/gcode/moves.json"))
        .expect("valid JSON")
}

fn f(v: &Value) -> f32 {
    v.as_f64().expect("a number") as f32
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(1.0)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, b| {
        let _ = write!(text, "{b:02x}");
        text
    })
}

#[test]
fn every_case_matches_its_bytes_and_drawing() {
    let vectors = vectors();
    let cases = vectors["cases"].as_array().expect("cases");
    assert!(cases.len() >= 10);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let m = &case["move"];
        let byte = |key: &str| m[key].as_u64().unwrap() as u8;
        let segment = Segment::new(
            byte("kind"),
            byte("feature"),
            byte("tool"),
            byte("fan"),
            f(&m["width"]),
            f(&m["height"]),
            f(&m["speed"]),
        );
        let start: Vec<f32> = m["start"].as_array().unwrap().iter().map(f).collect();
        let end: Vec<f32> = m["end"].as_array().unwrap().iter().map(f).collect();
        let points: Vec<u8> = start
            .iter()
            .chain(&end)
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert_eq!(
            hex(&points),
            case["bytes"]["points"].as_str().unwrap(),
            "{name}: points"
        );
        assert_eq!(
            hex(bytemuck::bytes_of(&segment)),
            case["bytes"]["segment"].as_str().unwrap(),
            "{name}: segment"
        );

        let drawn = rules::drawn(
            [start[0], start[1], start[2]],
            [end[0], end[1], end[2]],
            &segment,
        );
        match (case["draws"].as_str().unwrap(), drawn) {
            ("bead", Drawn::Bead { width, height }) => {
                assert!(
                    close(width, f(&case["bead"]["width"])),
                    "{name}: bead width {width}"
                );
                assert!(
                    close(height, f(&case["bead"]["height"])),
                    "{name}: bead height {height}"
                );
                let values = &case["values"];
                for (key, colouring) in [
                    ("speed", coloring::SPEED),
                    ("fan", coloring::FAN),
                    ("height", coloring::HEIGHT),
                    ("width", coloring::WIDTH),
                    ("flow", coloring::FLOW),
                ] {
                    let got = rules::value(&segment, colouring).unwrap();
                    assert!(
                        close(got, f(&values[key])),
                        "{name}: {key} {got} vs {}",
                        values[key]
                    );
                }
            }
            ("travel", Drawn::Travel) | ("nothing", Drawn::Nothing) => {}
            (expected, got) => panic!("{name}: expected {expected}, drew {got:?}"),
        }
    }
}

#[test]
fn tool_colours_and_gradient_positions() {
    let vectors = vectors();
    for case in vectors["toolColor"].as_array().unwrap() {
        let index = rules::tool_index(
            case["tool"].as_u64().unwrap() as u8,
            case["toolCount"].as_u64().unwrap() as u32,
        );
        assert_eq!(u64::from(index), case["index"].as_u64().unwrap(), "{case}");
    }
    for case in vectors["gradient"].as_array().unwrap() {
        let t = rules::gradient_position(f(&case["value"]), f(&case["min"]), f(&case["max"]));
        assert!(close(t, f(&case["t"])), "{case}: {t}");
    }
}

#[test]
fn the_shader_states_the_same_rules() {
    // The WGSL is the GPU's copy of `rules`; these are the lines that must agree with it.
    let wgsl = sampo3d_render::layers::gcode::GCODE_WGSL;
    for line in [
        "if kind != KIND_EXTRUSION || !is_visible(feature) || len < 1e-5",
        "let hw = max(s.width, 0.05) * 0.5;",
        "let hh = max(s.height, 0.05) * 0.5;",
        "case 2u: { value = f32(s.info >> 24u) / 255.0; }",
        "case 5u: { value = max(0.0, (s.width - s.height) * s.height + 0.785398 * s.height * s.height) * s.speed; }",
        "default: { return palette.tools[min(tool, gcode.tool_count - 1u)].rgb; }",
        "if span > 1e-6 { t = (value - gcode.range_min) / span; }",
        "let x = clamp(t, 0.0, 1.0) * 4.0;",
    ] {
        assert!(wgsl.contains(line), "gcode.wgsl no longer says: {line}");
    }
}
