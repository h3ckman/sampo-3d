// SPDX-License-Identifier: MPL-2.0
//! Name Keychain and Name Plate: what they build and what they check.

mod common;

use common::{build, genus, mesh};
use serde_json::{Value, json};
use viewportkit_catalog::{Keychain, registry};
use viewportkit_generators::{BuildError, Context, Finding, Generator};

fn check(id: &str, values: Value) -> Vec<Finding> {
    registry().check(id, &values, &Context::default())
}

fn keys(findings: &[Finding]) -> Vec<&str> {
    findings.iter().map(|f| f.key.as_str()).collect()
}

/// Builds, and asserts one watertight piece with no warnings beyond `allowed`.
fn one_piece(id: &str, values: Value) -> viewportkit_generators::Mesh {
    let built = build(id, values.clone()).unwrap_or_else(|e| panic!("{id} {values}: {e}"));
    let m = mesh(&built).clone();
    assert!(m.is_watertight(), "{id} {values}: not watertight");
    assert_eq!(m.piece_count(), 1, "{id} {values}: pieces");
    assert!(built.parts.stats().volume > 0.0);
    m
}

#[test]
fn defaults_build_one_watertight_piece_without_findings() {
    for id in ["text-keychain", "name-plate"] {
        let built = build(id, json!({})).unwrap();
        assert_eq!(built.findings, Vec::new(), "{id}");
        let m = mesh(&built);
        assert!(m.is_watertight(), "{id}");
        assert_eq!(m.piece_count(), 1, "{id}");
        let bounds = m.bounds().unwrap();
        assert!(bounds.min[2].abs() < 1e-6, "{id} stands on Z = 0");
        for k in 0..2 {
            assert!(
                (bounds.min[k] + bounds.max[k]).abs() < 1e-3,
                "{id} centered"
            );
        }
    }
}

#[test]
fn mia_on_a_keychain_is_one_piece_with_the_dot_on_the_plate() {
    for font in ["pacifico", "fredoka-bold", "great-vibes", "inter-bold"] {
        let m = one_piece(
            "text-keychain",
            json!({"text": "Mia", "font": font, "letter_height": 20}),
        );
        assert_eq!(genus(&m), 1, "{font}: the ring hole goes through");
    }
    // A narrow border leaves the dot and a second word apart until they're bridged.
    for text in ["Mia", "Anna Lee", "i i i"] {
        for border in [1.0, 2.5] {
            one_piece(
                "text-keychain",
                json!({"text": text, "font": "pacifico", "border": border}),
            );
        }
    }
}

#[test]
fn every_ring_side_builds_and_the_hole_goes_through() {
    for (side, holes) in [("left", 1), ("right", 1), ("none", 0)] {
        for hole in [2.5, 4.0, 8.0] {
            let values = json!({"ring_side": side, "hole": hole});
            let m = one_piece("text-keychain", values.clone());
            assert_eq!(genus(&m), holes, "{values}");
        }
    }
    // The hole is empty where the build says it is.
    let k = Keychain::from_values(&json!({"ring_side": "right"}), &Context::default()).unwrap();
    let centre = k.hole_centre().unwrap().unwrap();
    let with = build("text-keychain", json!({"ring_side": "right"})).unwrap();
    let bounds = mesh(&with).bounds().unwrap();
    assert!(centre[0] as f32 > 0.0 && (centre[0] as f32) < bounds.max[0]);
}

#[test]
fn a_ring_adds_a_tab_at_the_chosen_end() {
    let size = |side: &str| {
        let built = build("text-keychain", json!({"ring_side": side})).unwrap();
        let b = mesh(&built).bounds().unwrap();
        b.size()[0]
    };
    let none = size("none");
    let left = size("left");
    // The tab adds the hole and one wall past the plate's end.
    let expected = 4.0 + 2.5;
    assert!((left - none - expected).abs() < 0.05, "{left} vs {none}");
    assert!((size("right") - left).abs() < 0.05);
}

#[test]
fn every_shape_and_style_builds_watertight() {
    for shape in ["rectangle", "rounded", "pill", "oval", "follow_letters"] {
        for style in ["raised", "cut_in"] {
            for text in ["Mia", "Anna Lee", "Thingforge"] {
                let values = json!({"text": text, "shape": shape, "text_style": style});
                let m = one_piece("name-plate", values.clone());
                assert_eq!(genus(&m), 0, "{values}");
            }
        }
    }
}

#[test]
fn shapes_hold_the_text_inside_the_margin() {
    let width = |shape: &str| {
        let built = build("name-plate", json!({"shape": shape, "text": "Mia"})).unwrap();
        mesh(&built).bounds().unwrap().size()
    };
    let rect = width("rectangle");
    assert!(
        (width("rounded")[0] - rect[0]).abs() < 1e-3,
        "rounded matches the rectangle"
    );
    let pill = width("pill");
    assert!(pill[0] > rect[0] && (pill[1] - rect[1]).abs() < 1e-3);
    let oval = width("oval");
    let k = std::f32::consts::SQRT_2;
    assert!((oval[0] - rect[0] * k).abs() < 0.01 && (oval[1] - rect[1] * k).abs() < 0.01);
}

#[test]
fn cut_in_text_removes_and_raised_text_adds() {
    let volume = |style: &str| {
        build("name-plate", json!({"text_style": style}))
            .unwrap()
            .parts
            .stats()
            .volume
    };
    let plain = volume("raised");
    let cut = volume("cut_in");
    assert!(cut < plain);
}

#[test]
fn great_vibes_at_8_mm_warns_thin_strokes() {
    for id in ["text-keychain", "name-plate"] {
        let values = json!({"text": "Mia", "font": "great-vibes", "letter_height": 8});
        let findings = check(id, values.clone());
        assert_eq!(keys(&findings), ["text.thin_strokes"], "{id}");
        let f = &findings[0];
        assert!(!f.is_error());
        assert_eq!(f.arguments["min_stroke"], 1.5);
        assert!(!f.arguments["clusters"].as_array().unwrap().is_empty());
        assert_eq!(f.settings, ["text", "font", "letter_height"]);
        // A warning travels with the parts.
        let built = build(id, values).unwrap();
        assert_eq!(keys(&built.findings), ["text.thin_strokes"]);
    }
    // Fredoka at its default size has none.
    assert_eq!(check("text-keychain", json!({"text": "Mia"})), Vec::new());
}

#[test]
fn missing_glyphs_are_an_error_naming_them() {
    for id in ["text-keychain", "name-plate"] {
        let findings = check(id, json!({"text": "猫"}));
        assert_eq!(keys(&findings), ["text.missing_glyphs"], "{id}");
        assert!(findings[0].is_error());
        assert_eq!(findings[0].arguments["characters"], "猫");
        assert_eq!(findings[0].settings, ["text", "font"]);
        assert!(matches!(
            build(id, json!({"text": "猫"})),
            Err(BuildError::Invalid { .. })
        ));
    }
}

#[test]
fn text_of_spaces_is_an_error() {
    let findings = check("name-plate", json!({"text": "   "}));
    assert_eq!(keys(&findings), ["text.empty"]);
}

#[test]
fn cut_in_deeper_than_the_floor_allows_is_an_error() {
    let findings = check(
        "name-plate",
        json!({"text_style": "cut_in", "depth": 2.0, "thickness": 3.0}),
    );
    assert_eq!(keys(&findings), ["name-plate.cut_too_deep"]);
    assert!(findings[0].is_error());
    let max = findings[0].arguments["maximum"].as_f64().unwrap();
    assert!((max - 1.8).abs() < 1e-9);
    assert_eq!(findings[0].settings, ["depth", "thickness", "text_style"]);
    // At the limit it builds; raised text that deep is fine.
    assert_eq!(
        check(
            "name-plate",
            json!({"text_style": "cut_in", "depth": 1.8, "thickness": 3.0})
        ),
        Vec::new()
    );
    assert_eq!(
        check(
            "name-plate",
            json!({"text_style": "raised", "depth": 2.0, "thickness": 3.0})
        ),
        Vec::new()
    );
}

#[test]
fn raised_under_the_minimum_is_an_error() {
    let findings = check("text-keychain", json!({"raised": 0.4}));
    assert_eq!(keys(&findings), ["values.below_minimum"]);
    assert_eq!(findings[0].settings, ["raised"]);
    let findings = check("name-plate", json!({"depth": 0.5}));
    assert_eq!(keys(&findings), ["values.below_minimum"]);
}

#[test]
fn an_unknown_font_is_an_error() {
    for id in ["text-keychain", "name-plate"] {
        let findings = check(id, json!({"font": "comic-sans"}));
        assert_eq!(keys(&findings), ["text.unknown_font"], "{id}");
        assert!(findings[0].is_error());
        assert_eq!(findings[0].arguments["font"], "comic-sans");
        assert_eq!(findings[0].settings, ["font"]);
    }
}

#[test]
fn a_registered_font_can_be_used() {
    let bytes = include_bytes!("../../../../third_party/fonts/pacifico/Pacifico-Regular.ttf");
    let info = viewportkit_catalog::register_font("device-test-pacifico", bytes.to_vec()).unwrap();
    assert!(!info.bundled);
    assert!(
        viewportkit_catalog::fonts()
            .iter()
            .any(|f| f.id == "device-test-pacifico")
    );
    one_piece(
        "text-keychain",
        json!({"text": "Emma", "font": "device-test-pacifico"}),
    );
    // The same id twice, and bytes that aren't a font, are refused.
    let refused =
        |id: &str, bytes: Vec<u8>| viewportkit_catalog::register_font(id, bytes).unwrap_err();
    let taken = refused("device-test-pacifico", bytes.to_vec());
    assert_eq!(taken.key, "text.bad_font_id");
    assert_eq!(taken.arguments["reason"], "taken");
    assert_eq!(taken.settings, ["font"]);
    assert_eq!(refused("device-junk", vec![0; 64]).key, "text.invalid_font");
}

#[test]
fn registered_font_ids_start_with_device_and_stay_short() {
    let bytes = include_bytes!("../../../../third_party/fonts/fredoka/Fredoka-Bold.ttf");
    let reason = |id: &str| {
        viewportkit_catalog::register_font(id, bytes.to_vec())
            .unwrap_err()
            .arguments["reason"]
            .clone()
    };
    // A bundled font's id, any id without the prefix, and the prefix alone.
    for id in ["pacifico", "my-font", "Device-font", "device-", ""] {
        assert_eq!(reason(id), "not_device", "{id:?}");
    }
    let long = format!("device-{}", "a".repeat(194));
    assert_eq!(reason(&long), "too_long");
    let longest = format!("device-{}", "a".repeat(193));
    assert_eq!(longest.chars().count(), 200);
    assert!(viewportkit_catalog::register_font(&longest, bytes.to_vec()).is_ok());
}

#[test]
fn text_is_one_line() {
    for id in ["text-keychain", "name-plate"] {
        for text in ["Mia\nLeo", "Mia\n", "\n"] {
            let findings = check(id, json!({"text": text}));
            assert_eq!(keys(&findings), ["text.multiple_lines"], "{id} {text:?}");
            assert!(findings[0].is_error());
            assert_eq!(findings[0].settings, ["text"]);
            assert!(matches!(
                build(id, json!({"text": text})),
                Err(BuildError::Invalid { .. })
            ));
        }
    }
}

#[test]
fn text_that_draws_nothing_is_an_error() {
    for id in ["text-keychain", "name-plate"] {
        for text in ["\u{0007}", "\u{00AD}", "\u{200B}", "\u{200B}\u{00AD} "] {
            let findings = check(id, json!({"text": text}));
            assert_eq!(keys(&findings), ["text.empty"], "{id} {text:?}");
            assert_eq!(findings[0].settings, ["text"]);
            assert!(matches!(
                build(id, json!({"text": text})),
                Err(BuildError::Invalid { .. })
            ));
        }
        // Mixed with letters, they build.
        one_piece(id, json!({"text": "Mi\u{200B}a\u{00AD}"}));
    }
}

#[test]
fn every_bundled_font_builds_a_keychain() {
    for font in viewportkit_catalog::fonts()
        .into_iter()
        .filter(|f| f.bundled)
    {
        let values = json!({"text": "Thingforge", "font": font.id, "letter_height": 14});
        let built =
            build("text-keychain", values.clone()).unwrap_or_else(|e| panic!("{values}: {e}"));
        let m = mesh(&built);
        assert!(m.is_watertight(), "{values}");
        assert_eq!(m.piece_count(), 1, "{values}");
    }
}

/// `cargo test --release -p viewportkit-catalog --test generators -- --ignored --nocapture timing`
/// The plan's bar is 250 ms on an A17 Pro, check and build together.
#[test]
#[ignore]
fn timing_default_builds() {
    use std::time::Instant;
    let registry = registry();
    let cx = Context::default();
    for id in ["text-keychain", "name-plate"] {
        let mut times = Vec::new();
        for _ in 0..5 {
            let start = Instant::now();
            let built = registry.build(id, &json!({}), &cx).unwrap();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(built.parts.stats().pieces, 1);
        }
        let start = Instant::now();
        let _ = registry.check(id, &json!({}), &cx);
        let check_ms = start.elapsed().as_secs_f64() * 1000.0;
        times.sort_by(f64::total_cmp);
        println!(
            "{id}: build (check included) min {:.1} ms, median {:.1} ms, max {:.1} ms; check alone {:.1} ms",
            times[0], times[2], times[4], check_ms
        );
    }
}

/// Many separate words on plates that follow them: the bridging's worst case. Run as
/// `timing_default_builds`.
#[test]
#[ignore]
fn timing_many_words() {
    use std::time::Instant;
    let registry = registry();
    let cx = Context::default();
    let text = "W W W W W W W W W W W W W W W W W W W W";
    for (id, values) in [
        (
            "name-plate",
            json!({"text": text, "letter_height": 60, "shape": "follow_letters", "margin": 1}),
        ),
        (
            "text-keychain",
            json!({"text": &text[..23], "letter_height": 40, "border": 1}),
        ),
    ] {
        let start = Instant::now();
        let built = registry.build(id, &values, &cx).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let stats = built.parts.stats();
        assert_eq!(stats.pieces, 1);
        assert!(stats.watertight);
        println!("{id}, {values}: {ms:.1} ms, {} triangles", stats.triangles);
    }
}
