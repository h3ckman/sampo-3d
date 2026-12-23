// SPDX-License-Identifier: MPL-2.0
//! The 3D text benchmark (h3ckman/sampo-3d#80; question 8 of forge's 3D memory plan,
//! <https://github.com/h3ckman/forge/blob/main/docs/plans/3d-memory.md>):
//! what one keystroke costs in the Keychain and Name Plate generators.
//!
//! `cargo bench -p sampo3d-bench --bench text`. The run file goes to `SAMPO3D_BENCH_OUT` (a
//! folder), else `target/bench-runs/`.
//!
//! Per keystroke (the text grown by one character at its end, so the generator runs on the new
//! text with nothing cached but the fonts), it times `check` and `build` as the app calls them,
//! through the generator registry. Then the build's steps, run the way the generators run them
//! with the same public calls: shaping alone (rustybuzz on the font's bytes); layout (shaping
//! plus outline flattening, so flattening is layout less shaping); the glyph union (the
//! outline filled, unioned and welded into one shape); the plate outline with both shapes
//! placed where the generator places them; and the extrusion
//! with the 3D union to a mesh. The registry's build runs the generator's check first
//! (`sampo3d-generators/src/registry.rs`, `build_entry`), so the steps' sum plus one check is
//! reported beside the real build, and a replica that drifts from the generator shows.
//!
//! And the editor's keystroke: one `preview` call through the registry, which checks once and
//! draws the pieces without the 3D union, judged against the pass mark (`PASS_MARK_SECONDS`:
//! 150 ms at the 95th percentile for 20 characters, in Fredoka and Pacifico alike). Beside it,
//! the check plus the build, summed run by run: a keystroke without the preview, which checks
//! twice.
//!
//! Measured only: no fixes.

use std::time::Instant;

use sampo3d_bench::run;
use sampo3d_catalog::{plate_outline, with_fonts};
use sampo3d_generators::Context;
use sampo3d_geometry::Shape;
use sampo3d_text::{LayoutOptions, sha256_hex};
use serde_json::{Value, json};

/// Version 3 adds the preview and the check plus the build beside it. Version 2: the
/// replica places the letters as the generators do (Name Plate's were left uncentered in version
/// 1), and the plate step is now its outline and that placement.
const VERSION: u32 = 3;
/// The pass mark (Alex, 2026-12-23; forge's 3D memory plan, question 8): the preview updates
/// within 300 ms of the last keystroke at the 95th percentile, for 20 characters, in Fredoka and
/// Pacifico alike. With the app's 150 ms wait, that leaves 150 ms for the check and the preview.
const PASS_MARK_SECONDS: f64 = 0.150;
/// The committed input: its first 5, 20 and 40 characters are the strings typed.
const TEXT: &str = "Ilmarinen forged the Sampo for the north";
/// The generators' default font (Latin), and a connected script whose letters overlap, the
/// glyph union's hard case. No Arabic or other joining-script font is bundled.
const FONTS: [&str; 2] = ["fredoka-bold", "pacifico"];
const COLD: usize = 1;
const WARM: usize = 30;

/// The lengths each generator takes: Keychain's text is at most 24 characters.
fn lengths(generator: &str) -> &'static [usize] {
    match generator {
        "text-keychain" => &[5, 20, 24],
        _ => &[5, 20, 40],
    }
}

/// Times `f` once cold, then `WARM` times, in seconds.
fn time(mut f: impl FnMut()) -> (f64, Vec<f64>) {
    let mut once = || {
        let start = Instant::now();
        f();
        start.elapsed().as_secs_f64()
    };
    let cold = (0..COLD).map(|_| once()).sum();
    (cold, (0..WARM).map(|_| once()).collect())
}

/// The build's steps for `generator`, as it runs them with its default settings: each step's
/// cold time and warm samples, by name.
fn steps(generator: &str, text: &str, font: &str) -> Vec<(&'static str, f64, Vec<f64>)> {
    // The generators' default letter heights: Keychain 14 mm, Name Plate 20 mm.
    let letter_height = if generator == "text-keychain" {
        14.0
    } else {
        20.0
    };
    let options = LayoutOptions {
        cap_height: letter_height,
        ..LayoutOptions::default()
    };
    let bytes = with_fonts(|t| t.bytes(font).map(<[u8]>::to_vec)).expect("a bundled font");
    let mut out = Vec::new();

    let (cold, warm) = time(|| {
        let face = rustybuzz::Face::from_slice(&bytes, 0).expect("a font face");
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        std::hint::black_box(rustybuzz::shape(&face, &[], buffer));
    });
    out.push(("shaping", cold, warm));

    let layout = || with_fonts(|t| t.layout(text, font, &options)).expect("the text lays out");
    let (cold, warm) = time(|| {
        std::hint::black_box(layout());
    });
    out.push(("layoutAndFlattening", cold, warm));

    let outline = layout();
    let (cold, warm) = time(|| {
        std::hint::black_box(outline.to_shape().check().expect("one shape"));
    });
    out.push(("glyphUnion", cold, warm));

    let letters = outline.to_shape().check().expect("one shape");
    // The plate, and both shapes placed where the generator places them: Keychain centers
    // plate and letters on the plate, Name Plate centers both on the letters' ink.
    let outlines = || -> (Shape, Shape) {
        if generator == "text-keychain" {
            // Keychain's defaults: border 2.5, a 4 mm ring hole on the left with its tab.
            let (border, hole) = (2.5, 4.0);
            let plate = plate_outline(&letters, border, (0.4f64 * letter_height).max(2.0));
            let bounds = plate.bounds().expect("a plate");
            let (r_hole, r_ring) = (hole / 2.0, hole / 2.0 + f64::max(border, 2.0));
            let (x, y) = (bounds.min[0] - r_hole, letter_height / 2.0);
            let height = bounds.max[1] - bounds.min[1];
            let strip = Shape::rectangle([2.0 * r_ring, height + 2.0])
                .translate([bounds.min[0], bounds.min[1] - 1.0]);
            let end = plate.intersection(&strip);
            let tab = Shape::hull_all(&[Shape::circle(r_ring).translate([x, y]), end]);
            let plate = plate
                .union(&tab)
                .difference(&Shape::circle(r_hole).translate([x, y]))
                .check()
                .expect("a plate");
            let b = plate.bounds().expect("a plate");
            let centre = [-(b.min[0] + b.max[0]) / 2.0, -(b.min[1] + b.max[1]) / 2.0];
            (plate.translate(centre), letters.translate(centre))
        } else {
            // Name Plate's defaults: a rounded rectangle, margin 5, around the letters' ink,
            // the letters centered on it.
            let ink = letters.bounds().expect("ink");
            let centre = [
                -(ink.min[0] + ink.max[0]) / 2.0,
                -(ink.min[1] + ink.max[1]) / 2.0,
            ];
            let placed = letters.translate(centre).check().expect("letters");
            let [tw, th] = ink.size();
            let m = 5.0;
            let (w, h) = (tw + 2.0 * m, th + 2.0 * m);
            let plate = Shape::rounded_rectangle([w, h], m).translate([-w / 2.0, -h / 2.0]);
            (plate.check().expect("a plate"), placed)
        }
    };
    let (cold, warm) = time(|| {
        std::hint::black_box(outlines());
    });
    out.push(("plateOutlineAndPlacement", cold, warm));

    let (plate, letters) = outlines();
    let (thickness, raised) = if generator == "text-keychain" {
        (2.4, 1.2)
    } else {
        (3.0, 1.0)
    };
    let (cold, warm) = time(|| {
        let base = plate.extrude(thickness);
        let letters = letters.extrude(raised).translate([0.0, 0.0, thickness]);
        std::hint::black_box(base.union(&letters).check().expect("one solid").to_mesh());
    });
    out.push(("extrusionAndUnion", cold, warm));
    out
}

fn main() {
    let registry = sampo3d_catalog::registry();
    let context = Context::new(Default::default(), Default::default());
    let mut benchmarks = Vec::new();
    eprintln!(
        "generator      font          chars  check p50 ms  build p50 ms  build p95 ms  steps+check p50 ms  check+build p95 ms  preview p95 ms"
    );
    for generator in ["text-keychain", "name-plate"] {
        for font in FONTS {
            for &n in lengths(generator) {
                let text: String = TEXT.chars().take(n).collect();
                let values = json!({ "text": text, "font": font });
                let findings = registry.check(generator, &values, &context);
                assert!(
                    findings
                        .iter()
                        .all(|f| f.severity != sampo3d_generators::Severity::Error),
                    "{generator} {font} {n}: {findings:?}"
                );
                let (check_cold, check) = time(|| {
                    std::hint::black_box(registry.check(generator, &values, &context));
                });
                let (build_cold, build) = time(|| {
                    std::hint::black_box(
                        registry
                            .build(generator, &values, &context)
                            .expect("it builds"),
                    );
                });
                let (preview_cold, preview) = time(|| {
                    std::hint::black_box(
                        registry
                            .preview(generator, &values, &context)
                            .expect("it previews"),
                    );
                });
                // A keystroke without the preview, run by run: the check, then the build (which
                // checks again).
                let check_and_build: Vec<f64> =
                    check.iter().zip(&build).map(|(c, b)| c + b).collect();
                let steps = steps(generator, &text, font);
                let ms = |v: &[f64], q: &str| {
                    sampo3d_bench::stats::summary(v).unwrap()[q]
                        .as_f64()
                        .unwrap()
                        * 1e3
                };
                // The build's own steps, plus the check it runs first.
                let step_sum: f64 = steps.iter().map(|(_, _, w)| ms(w, "median")).sum::<f64>()
                    + ms(&check, "median");
                eprintln!(
                    "{generator:<14} {font:<13} {n:>5}  {:>12.2}  {:>12.2}  {:>12.2}  {:>18.2}  {:>18.2}  {:>14.2}",
                    ms(&check, "median"),
                    ms(&build, "median"),
                    percentile(&build, 0.95) * 1e3,
                    step_sum,
                    percentile(&check_and_build, 0.95) * 1e3,
                    percentile(&preview, 0.95) * 1e3,
                );
                let params = format!("font={font},chars={n}");
                benchmarks.push(run::benchmark(
                    &format!("text.keystroke/{generator}.check[{params}]"),
                    VERSION,
                    &[("wallClock", check_cold)],
                    &[("wallClock", check.clone())],
                    json!({ "p95": percentile(&check, 0.95) }),
                ));
                let mut cold: Vec<(&str, f64)> = vec![("wallClock", build_cold)];
                let mut samples: Vec<(&str, Vec<f64>)> = vec![("wallClock", build.clone())];
                for (name, c, w) in &steps {
                    cold.push((name, *c));
                    samples.push((name, w.clone()));
                }
                benchmarks.push(run::benchmark(
                    &format!("text.keystroke/{generator}.preview[{params}]"),
                    VERSION,
                    &[("wallClock", preview_cold)],
                    &[("wallClock", preview.clone())],
                    json!({
                        "p95": percentile(&preview, 0.95),
                        "checkPlusBuildP95": percentile(&check_and_build, 0.95),
                        "passMarkSeconds": PASS_MARK_SECONDS,
                        "withinPassMark": percentile(&preview, 0.95) <= PASS_MARK_SECONDS,
                    }),
                ));
                benchmarks.push(run::benchmark(
                    &format!("text.keystroke/{generator}.build[{params}]"),
                    VERSION,
                    &cold,
                    &samples,
                    json!({
                        "p95": percentile(&build, 0.95),
                        "stepsPlusCheckMedianSeconds": step_sum / 1e3,
                        "text": text,
                    }),
                ));
            }
        }
    }
    let fonts: Value = FONTS
        .iter()
        .map(|f| {
            let bytes = with_fonts(|t| t.bytes(f).map(<[u8]>::to_vec)).expect("a bundled font");
            (f.to_string(), json!(sha256_hex(&bytes)))
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    let mut file = run::run_file("cargo-bench", benchmarks);
    file["inputs"] =
        json!({ "text": TEXT, "fontSha256": fonts, "warmRuns": WARM, "coldRuns": COLD });
    let folder = std::env::var_os("SAMPO3D_BENCH_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-runs")
        });
    std::fs::create_dir_all(&folder).expect("the output folder");
    let path = folder.join("text.run.json");
    std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).expect("the run file");
    eprintln!("run file: {}", path.display());
}

/// The `q` quantile of `values`, by the same interpolation as every summary in the run file.
fn percentile(values: &[f64], q: f64) -> f64 {
    sampo3d_bench::stats::quantile_of(values, q)
}
