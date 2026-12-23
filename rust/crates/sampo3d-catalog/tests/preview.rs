// SPDX-License-Identifier: MPL-2.0
//! The previews (h3ckman/sampo-3d#84): Name Keychain and Name Plate draw their pieces as
//! separate shells with the exact build's findings, bounds and bed-fit warning; the other five
//! generators draw their exact build and say so.

use sampo3d_catalog::{Keychain, registry};
use sampo3d_generators::{
    Bed, Bounds, Build, BuildError, Context, Generator, Preview, Printer, Registry,
};
use serde_json::{Value, json};

/// How far a preview's box may sit from the exact part's: the 3D union's float rounding.
const BOUNDS_TOLERANCE_MM: f32 = 1e-3;

fn close(a: Option<Bounds>, b: Option<Bounds>, what: &str) {
    let (Some(a), Some(b)) = (a, b) else {
        panic!("{what}: a box is missing: {a:?} {b:?}");
    };
    for axis in 0..3 {
        assert!(
            (a.min[axis] - b.min[axis]).abs() <= BOUNDS_TOLERANCE_MM
                && (a.max[axis] - b.max[axis]).abs() <= BOUNDS_TOLERANCE_MM,
            "{what}: preview {a:?}, exact {b:?}"
        );
    }
}

/// Previews and builds `values`, and checks they agree: findings, bounds, the filled values;
/// every shell the preview draws is closed.
fn agree(registry: &Registry, id: &str, values: &Value, cx: &Context) {
    let what = format!("{id} {values}");
    let previewed = registry
        .preview(id, values, cx)
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    let built = registry
        .build(id, values, cx)
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    let Preview::Separate(parts) = &previewed.preview else {
        panic!("{what}: not a separate preview");
    };
    assert_eq!(parts.len(), 1, "{what}");
    assert_eq!(parts[0].id, built.parts.parts[0].id, "{what}");
    assert!(parts[0].mesh.is_watertight(), "{what}: an open shell");
    assert_eq!(previewed.findings, built.findings, "{what}");
    assert_eq!(previewed.values, built.values, "{what}");
    close(previewed.bounds, built.parts.stats().bounds, &what);
}

#[test]
fn keychains_preview_with_the_builds_findings_and_bounds() {
    let registry = registry();
    let cx = Context::default();
    for font in ["fredoka-bold", "pacifico"] {
        for side in ["left", "right", "none"] {
            for text in ["Mia", "Ilmarinen forged the"] {
                let values = json!({"text": text, "font": font, "ring_side": side});
                agree(&registry, "text-keychain", &values, &cx);
            }
        }
    }
    // A warning travels with the preview as with the build.
    let thin = json!({"text": "Ilmarinen", "font": "great-vibes", "letter_height": 8});
    agree(&registry, "text-keychain", &thin, &cx);
    let warned = registry.preview("text-keychain", &thin, &cx).unwrap();
    assert!(warned.findings.iter().any(|f| f.key == "text.thin_strokes"));
}

#[test]
fn name_plates_preview_every_shape_and_style() {
    let registry = registry();
    let cx = Context::default();
    for shape in ["rectangle", "rounded", "pill", "oval", "follow_letters"] {
        for style in ["raised", "cut_in"] {
            for font in ["fredoka-bold", "pacifico"] {
                let values = json!({"text": "Ilmarinen", "font": font, "shape": shape,
                                    "text_style": style});
                agree(&registry, "name-plate", &values, &cx);
            }
        }
    }
}

#[test]
fn a_preview_too_large_for_the_bed_warns_as_the_build_does() {
    let registry = registry();
    let cx = Context::new(
        Printer {
            bed: Some(Bed {
                width: 60.0,
                depth: 60.0,
                height: 60.0,
            }),
            ..Printer::default()
        },
        Default::default(),
    );
    let long = json!({"text": "Ilmarinen forged", "letter_height": 20});
    for id in ["text-keychain", "name-plate"] {
        agree(&registry, id, &long, &cx);
        let previewed = registry.preview(id, &long, &cx).unwrap();
        let warning = previewed
            .findings
            .iter()
            .find(|f| f.key == "parts.larger_than_bed")
            .unwrap_or_else(|| panic!("{id}: no bed warning"));
        let built = registry.build(id, &long, &cx).unwrap();
        let exact = built
            .findings
            .iter()
            .find(|f| f.key == "parts.larger_than_bed")
            .unwrap();
        assert_eq!(warning, exact, "{id}");
    }
}

#[test]
fn errors_stop_a_preview_with_the_builds_findings() {
    let registry = registry();
    let cx = Context::default();
    for (id, values) in [
        ("text-keychain", json!({"font": "no-such-font"})),
        ("text-keychain", json!({"text": "   "})),
        (
            "name-plate",
            json!({"text_style": "cut_in", "depth": 5, "thickness": 3}),
        ),
    ] {
        let preview = registry.preview(id, &values, &cx);
        assert!(
            matches!(preview, Err(BuildError::Invalid { .. })),
            "{id} {values}"
        );
        assert_eq!(
            preview.map(|_| ()),
            registry.build(id, &values, &cx).map(|_| ()),
            "{id} {values}"
        );
    }
}

#[test]
fn the_other_generators_draw_their_exact_build() {
    let registry = registry();
    let cx = Context::default();
    for id in [
        "spacer",
        "round-holder",
        "box-with-lid",
        "block",
        "basic-shape",
    ] {
        let previewed = registry.preview(id, &json!({}), &cx).unwrap();
        let built = registry.build(id, &json!({}), &cx).unwrap();
        assert_eq!(previewed.preview, Preview::Exact(built.parts), "{id}");
        assert_eq!(previewed.findings, built.findings, "{id}");
    }
}

#[test]
fn a_cancelled_preview_stops() {
    let cx = Context::default().with_cancel(Default::default());
    cx.cancel_flag().cancel();
    let keychain = Keychain::from_values(&json!({}), &Context::default()).unwrap();
    assert_eq!(keychain.preview(&cx), Err(BuildError::Cancelled));
    assert_eq!(
        registry().preview("name-plate", &json!({}), &cx),
        Err(BuildError::Cancelled)
    );
}

#[test]
fn the_same_values_give_the_same_preview() {
    let registry = registry();
    let values = json!({"text": "Ilmarinen", "font": "pacifico"});
    let a = registry.preview("text-keychain", &values, &Context::default());
    let b = registry.preview("text-keychain", &values, &Context::default());
    assert_eq!(a, b);
}
