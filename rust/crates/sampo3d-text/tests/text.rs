// SPDX-License-Identifier: MPL-2.0
//! Layout, shapes and the font table, against the bundled fonts.
#![cfg(feature = "bundled-fonts")]

use sampo3d_generators::BuildError;
use sampo3d_text::{Align, Direction, FontTable, LayoutOptions, TextError, thin_strokes};

fn at(cap_height: f64) -> LayoutOptions {
    LayoutOptions {
        cap_height,
        ..LayoutOptions::default()
    }
}

#[test]
fn mia_in_pacifico_is_one_watertight_piece_and_a_dot() {
    let fonts = FontTable::new();
    let outline = fonts.layout("Mia", "pacifico", &at(14.0)).unwrap();
    let shape = outline.to_shape().check().unwrap();
    let mut pieces = shape.decompose();
    pieces.sort_by(|a, b| b.area().total_cmp(&a.area()));
    // The joined letters, and the i's dot (plan §5.1: a dot is its own piece).
    assert_eq!(pieces.len(), 2, "pieces after welding");
    let i = outline.glyphs.iter().find(|g| g.cluster == 1).unwrap();
    let dot = pieces[1].bounds().unwrap();
    let i_box = i.bounds.unwrap();
    assert!(dot.min[0] >= i_box.min[0] - 1e-6 && dot.max[0] <= i_box.max[0] + 1e-6);
    assert!(dot.min[1] > 7.0, "the dot sits above the x-height");
    assert!(pieces[1].area() < 0.05 * pieces[0].area());
    let mesh = shape.extrude(2.0).check().unwrap().to_mesh();
    assert!(mesh.is_watertight());
    assert_eq!(mesh.piece_count(), 2);
}

#[test]
fn joined_names_in_pacifico_are_one_piece() {
    let fonts = FontTable::new();
    for name in ["Emma", "Noah", "Leo", "Anna"] {
        let outline = fonts.layout(name, "pacifico", &at(14.0)).unwrap();
        let shape = outline.to_shape().check().unwrap();
        assert_eq!(shape.decompose().len(), 1, "{name}");
        let mesh = shape.extrude(2.0).check().unwrap().to_mesh();
        assert!(mesh.is_watertight(), "{name}");
        assert_eq!(mesh.piece_count(), 1, "{name}");
    }
}

#[test]
fn welding_closes_gaps_under_two_tenths() {
    let fonts = FontTable::new();
    let plain = fonts.layout("II", "inter-bold", &at(10.0)).unwrap();
    let gap = plain.glyphs[1].bounds.unwrap().min[0] - plain.glyphs[0].bounds.unwrap().max[0];
    assert!(gap > 0.5);
    // Letter spacing moves the second I to leave `want` between them.
    let with_gap = |want: f64| {
        let options = LayoutOptions {
            letter_spacing: want - gap,
            ..at(10.0)
        };
        fonts.layout("II", "inter-bold", &options).unwrap()
    };
    let close = with_gap(0.15);
    assert_eq!(close.to_shape_welded(0.0).decompose().len(), 2);
    assert_eq!(close.to_shape().decompose().len(), 1);
    let apart = with_gap(0.25);
    assert_eq!(apart.to_shape().decompose().len(), 2);
}

#[test]
fn great_vibes_small_is_thin_and_fredoka_is_not() {
    let fonts = FontTable::new();
    let vibes = fonts.layout("Mia", "great-vibes", &at(8.0)).unwrap();
    let thin = thin_strokes(&vibes.to_shape(), &vibes, 0.8).unwrap();
    assert!(
        !thin.is_empty(),
        "Great Vibes at 8 mm should have thin parts"
    );
    assert!(thin.iter().all(|p| !p.clusters.is_empty()));

    let fredoka = fonts.layout("Mia", "fredoka-bold", &at(14.0)).unwrap();
    let thin = thin_strokes(&fredoka.to_shape(), &fredoka, 0.8).unwrap();
    assert!(thin.is_empty(), "Fredoka Bold at 14 mm: {thin:?}");
}

#[test]
fn thin_strokes_rejects_a_bad_minimum() {
    let fonts = FontTable::new();
    let outline = fonts.layout("A", "inter-bold", &at(10.0)).unwrap();
    let shape = outline.to_shape();
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            thin_strokes(&shape, &outline, bad),
            Err(TextError::InvalidOption { what: "min_stroke" })
        ));
    }
}

#[test]
fn kerning_changes_the_advance_of_av() {
    let fonts = FontTable::new();
    let kerned = fonts.layout("AV", "inter-bold", &at(10.0)).unwrap();
    let plain = fonts
        .layout(
            "AV",
            "inter-bold",
            &LayoutOptions {
                kerning: false,
                ..at(10.0)
            },
        )
        .unwrap();
    assert!(
        kerned.advance() < plain.advance() - 0.1,
        "kerned {} vs plain {}",
        kerned.advance(),
        plain.advance()
    );
}

#[test]
fn letter_spacing_adds_between_letters_only() {
    let fonts = FontTable::new();
    let plain = fonts.layout("Thing", "inter-bold", &at(10.0)).unwrap();
    let spaced = fonts
        .layout(
            "Thing",
            "inter-bold",
            &LayoutOptions {
                letter_spacing: 1.0,
                ..at(10.0)
            },
        )
        .unwrap();
    assert!((spaced.advance() - plain.advance() - 4.0).abs() < 1e-9);
}

#[test]
fn right_to_left_shapes_without_panicking() {
    let fonts = FontTable::new();
    let options = LayoutOptions {
        direction: Direction::RightToLeft,
        ..at(10.0)
    };
    let outline = fonts.layout("abc", "inter-bold", &options).unwrap();
    // Visual order: the last character comes first.
    let clusters: Vec<usize> = outline.glyphs.iter().map(|g| g.cluster).collect();
    assert_eq!(clusters, vec![2, 1, 0]);
    assert!(outline.glyphs[0].origin[0] < outline.glyphs[2].origin[0]);
    assert!(!outline.to_shape().is_empty());

    // Hebrew and Arabic aren't in the bundled subsets: reported, not a panic.
    for text in ["שלום", "مرحبا"] {
        let err = fonts.layout(text, "inter-bold", &at(10.0)).unwrap_err();
        assert!(matches!(err, TextError::MissingGlyphs { .. }), "{err}");
    }
}

#[test]
fn a_missing_character_is_reported() {
    let fonts = FontTable::new();
    let err = fonts
        .layout("Mia 猫 猫 ☃", "pacifico", &at(10.0))
        .unwrap_err();
    assert_eq!(
        err,
        TextError::MissingGlyphs {
            font: "pacifico".into(),
            characters: vec!['猫', '☃'],
        }
    );
    let BuildError::Failed { finding } = BuildError::from(err) else {
        panic!("not a failure")
    };
    assert_eq!(finding.key, "text.missing_glyphs");
}

#[test]
fn missing_glyphs_are_found_after_shaping() {
    let fonts = FontTable::new();
    // "e" + U+0301 composes to "é" in shaping, which every bundled font has, whether or not its
    // character map holds the combining accent on its own.
    for info in fonts.list() {
        let outline = fonts
            .layout("Re\u{301}my", &info.id, &at(10.0))
            .unwrap_or_else(|e| panic!("{}: {e}", info.id));
        assert!(!outline.contours().is_empty(), "{}", info.id);
    }
    // Archivo Black has "é" but no U+0301 of its own: with no precomposed "x́", the accent is
    // what's missing.
    assert_eq!(
        fonts.layout("x\u{301}", "archivo-black", &at(10.0)),
        Err(TextError::MissingGlyphs {
            font: "archivo-black".into(),
            characters: vec!['\u{301}'],
        })
    );
    // A missing character is still reported as the text has it, once, in text order.
    let err = fonts
        .layout("☃a猫\n猫☃", "inter-bold", &at(10.0))
        .unwrap_err();
    assert_eq!(
        err,
        TextError::MissingGlyphs {
            font: "inter-bold".into(),
            characters: vec!['☃', '猫'],
        }
    );
    // Invisible characters beside drawn ones are never missing.
    fonts
        .layout("Mi\u{200B}a\u{00A0}\u{200D}", "pacifico", &at(10.0))
        .unwrap();
    // The smallest cap height still lays out.
    fonts.layout("Mia", "pacifico", &at(0.5)).unwrap();
}

#[test]
fn empty_text_and_unknown_fonts_are_errors() {
    let fonts = FontTable::new();
    for text in [
        "",
        " ",
        "\n \n",
        "\u{200B}",
        "\u{00A0}",
        " \u{200B}\u{00A0}\u{FEFF}\n",
    ] {
        assert_eq!(
            fonts.layout(text, "pacifico", &at(10.0)),
            Err(TextError::EmptyText)
        );
    }
    assert_eq!(
        fonts.layout("Mia", "comic-sans", &at(10.0)),
        Err(TextError::UnknownFont {
            id: "comic-sans".into()
        })
    );
    for (bad, what) in [
        (
            LayoutOptions {
                cap_height: 0.0,
                ..at(1.0)
            },
            "cap_height",
        ),
        (at(f64::NAN), "cap_height"),
        (at(0.49), "cap_height"),
        (at(10_001.0), "cap_height"),
        (
            LayoutOptions {
                line_spacing: -1.0,
                ..at(10.0)
            },
            "line_spacing",
        ),
        (
            LayoutOptions {
                letter_spacing: f64::INFINITY,
                ..at(10.0)
            },
            "letter_spacing",
        ),
    ] {
        assert_eq!(
            fonts.layout("Mia", "pacifico", &bad),
            Err(TextError::InvalidOption { what })
        );
    }
}

#[test]
fn cap_height_is_the_height_of_h() {
    let fonts = FontTable::new();
    for info in fonts.list() {
        for cap in [5.0, 14.0, 40.0] {
            let outline = fonts.layout("H", &info.id, &at(cap)).unwrap();
            let top = outline.bounds().unwrap().max[1];
            assert!(
                (top - cap).abs() < 0.02,
                "{} at {cap}: H is {top} tall",
                info.id
            );
        }
    }
}

#[test]
fn every_bundled_font_lays_out_thingforge() {
    let fonts = FontTable::new();
    let list = fonts.list();
    assert_eq!(list.len(), 19);
    for info in list {
        assert!(info.bundled && info.license.is_some() && info.group.is_some());
        assert_eq!(info.sha256.len(), 64);
        let outline = fonts.layout("Thingforge", &info.id, &at(10.0)).unwrap();
        // Every glyph is drawn; ligatures (Lobster's "Th") may draw two letters as one.
        assert!(
            outline.glyphs.iter().all(|g| g.bounds.is_some()),
            "{}",
            info.id
        );
        let clusters: Vec<usize> = outline.glyphs.iter().map(|g| g.cluster).collect();
        assert_eq!(clusters.first(), Some(&0), "{}", info.id);
        assert!(clusters.windows(2).all(|w| w[0] < w[1]), "{}", info.id);
        assert!(clusters.len() >= 8, "{}", info.id);
        let shape = outline.to_shape().check().unwrap();
        assert!(shape.area() > 10.0, "{}: area {}", info.id, shape.area());
    }
    let flags = |id: &str| {
        let f = fonts.get(id).unwrap();
        (f.joins_letters, f.needs_big_sizes)
    };
    assert_eq!(flags("pacifico"), (true, false));
    assert_eq!(flags("great-vibes"), (true, true));
    assert_eq!(flags("inter-black"), (false, false));
}

#[test]
fn bundled_fonts_cover_latin_greek_and_cyrillic() {
    let fonts = FontTable::new();
    for id in ["inter-bold", "roboto-slab-bold", "jetbrains-mono-bold"] {
        fonts
            .layout("Łódź Ærø Ωμέγα Привет", id, &at(10.0))
            .unwrap();
    }
}

#[test]
fn lines_align_and_stack() {
    let fonts = FontTable::new();
    let text = "Hi\nThere";
    let left = fonts.layout(text, "inter-bold", &at(10.0)).unwrap();
    assert_eq!(left.lines.len(), 2);
    assert_eq!(left.lines[0].baseline, 0.0);
    assert!(left.lines[1].baseline < -10.0);
    assert_eq!(left.lines[1].characters, 3..8);
    assert_eq!(left.glyphs[left.lines[1].glyphs.start].cluster, 3);
    let centered = fonts
        .layout(
            text,
            "inter-bold",
            &LayoutOptions {
                align: Align::Center,
                ..at(10.0)
            },
        )
        .unwrap();
    for line in &centered.lines {
        assert!((line.left + line.advance / 2.0).abs() < 1e-9);
    }
    let right = fonts
        .layout(
            text,
            "inter-bold",
            &LayoutOptions {
                align: Align::Right,
                ..at(10.0)
            },
        )
        .unwrap();
    for line in &right.lines {
        assert!((line.left + line.advance).abs() < 1e-9);
    }
    let double = fonts
        .layout(
            text,
            "inter-bold",
            &LayoutOptions {
                line_spacing: 2.0,
                ..at(10.0)
            },
        )
        .unwrap();
    assert!((double.lines[1].baseline - 2.0 * left.lines[1].baseline).abs() < 1e-9);
}

#[test]
fn register_checks_the_bytes() {
    let mut fonts = FontTable::new();
    assert!(matches!(
        fonts.register("junk", b"not a font at all".to_vec()),
        Err(TextError::InvalidFont { .. })
    ));
    assert!(matches!(
        fonts.register("empty", Vec::new()),
        Err(TextError::InvalidFont { .. })
    ));
    let bytes = fonts.bytes("pacifico").unwrap().to_vec();
    let bundled = fonts.get("pacifico").unwrap();
    let info = fonts.register("my-pacifico", bytes.clone()).unwrap();
    assert_eq!(info.sha256, bundled.sha256);
    assert_eq!(info.sha256, sampo3d_text::sha256_hex(&bytes));
    assert!(!info.bundled && info.group.is_none() && info.license.is_none());
    assert_eq!(info.name, "Pacifico Regular");
    assert_eq!(fonts.get("my-pacifico"), Some(info));
    assert!(fonts.layout("Mia", "my-pacifico", &at(10.0)).is_ok());
    // Ids are unique, bundled or not.
    for id in ["my-pacifico", "pacifico", "", "  "] {
        assert!(matches!(
            fonts.register(id, bytes.clone()),
            Err(TextError::BadFontId { .. })
        ));
    }
}

#[test]
fn an_empty_table_has_no_fonts() {
    let fonts = FontTable::empty();
    assert!(fonts.list().is_empty());
    assert!(matches!(
        fonts.layout("Mia", "pacifico", &at(10.0)),
        Err(TextError::UnknownFont { .. })
    ));
}

#[test]
fn glyphs_carry_clusters_and_bounds() {
    let fonts = FontTable::new();
    let outline = fonts.layout("a b", "inter-bold", &at(10.0)).unwrap();
    let clusters: Vec<usize> = outline.glyphs.iter().map(|g| g.cluster).collect();
    assert_eq!(clusters, vec![0, 1, 2]);
    assert!(outline.glyphs[1].bounds.is_none(), "a space has no ink");
    let a = outline.glyphs[0].bounds.unwrap();
    let b = outline.glyphs[2].bounds.unwrap();
    assert!(a.max[0] < b.min[0]);
}

/// `cargo test --release -p sampo3d-text -- --ignored --nocapture timing`
#[test]
#[ignore]
fn timing_thingforge_in_pacifico() {
    use std::time::Instant;
    let fonts = FontTable::new();
    for _ in 0..3 {
        let start = Instant::now();
        let outline = fonts.layout("Thingforge", "pacifico", &at(14.0)).unwrap();
        let laid = start.elapsed();
        let shape = outline.to_shape();
        let shaped = start.elapsed();
        let solid = shape.extrude(2.0);
        let mesh = solid.to_mesh();
        let done = start.elapsed();
        println!(
            "layout {:?}, to_shape {:?}, extrude {:?}, total {:?}; {} triangles, {} pieces",
            laid,
            shaped - laid,
            done - shaped,
            done,
            mesh.triangle_count(),
            shape.decompose().len()
        );
    }
}
