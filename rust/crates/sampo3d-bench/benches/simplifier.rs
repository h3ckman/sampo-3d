// SPDX-License-Identifier: MPL-2.0
//! The simplifier trial (h3ckman/sampo-3d#79; question 6 of forge's 3D memory plan,
//! <https://github.com/h3ckman/forge/blob/main/docs/plans/3d-memory.md>):
//! Sampo3D's `decimate.rs` against meshoptimizer-rs, the pure-Rust meshoptimizer port.
//!
//! `cargo bench -p sampo3d-bench --bench simplifier`; with `SAMPO3D_GOLDEN_TRIPOSR` set, the
//! golden chair joins the inputs. Each case runs in its own process; the run file goes to
//! `SAMPO3D_BENCH_OUT` (a folder), else `target/bench-runs/`.
//!
//! Measured, never shipped: no swap, no removal.

use std::time::Instant;

use meshoptimizer_rs::{Limits, Positions, SimplifyOptions, SimplifySettings, Workspace, simplify};
use sampo3d_bench::{hausdorff, meshes, run};
use sampo3d_mesh::{Mesh, RepairOptions};
use serde_json::json;

/// The benchmark's version: bump it when the work or the inputs change.
/// Version 2: three warm runs for the generated blobs, the previous result dropped before each
/// run, and both directions of the Hausdorff distance recorded.
const VERSION: u32 = 2;
const TARGETS: [u32; 3] = [50, 10, 1];
const SIMPLIFIERS: [&str; 2] = ["decimate", "meshoptimizer-rs"];

/// Warm runs after the cold one, by input size.
fn warm_runs(input: &str) -> u32 {
    match input {
        "blob-5m" => 3,
        "blob-1m" => 3,
        _ => 4,
    }
}

/// `mesh` simplified to `target` triangles by `simplifier`, as a compact mesh.
fn simplified(mesh: &Mesh, simplifier: &str, target: usize) -> Mesh {
    match simplifier {
        "decimate" => mesh.decimated(target),
        "meshoptimizer-rs" => {
            // The port works on flat indices and keeps the input's vertex array; converting in
            // and compacting out are part of what a swap would run, so they're timed too.
            let indices = mesh.flat_indices();
            let settings = SimplifySettings {
                target_index_count: target * 3,
                // Relative to the mesh's extent: 1 lets it reach the target, as `decimated` does.
                target_error: 1.0,
                options: SimplifyOptions::EMPTY,
            };
            let mut workspace = Workspace::new(Limits {
                max_bytes: 16 << 30,
                ..Limits::default()
            });
            let out = simplify(
                &indices,
                Positions::from_packed(&mesh.positions),
                settings,
                &mut workspace,
            )
            .expect("meshoptimizer-rs simplifies");
            Mesh::from_flat(mesh.positions.clone(), &out.indices)
                .expect("indices into the input's positions")
                .compacted()
        }
        other => panic!("unknown simplifier {other}"),
    }
}

/// One case, in this process: prints one JSON line.
fn case(input: &str, simplifier: &str, percent: u32) {
    let mesh = meshes::input(input).unwrap_or_else(|e| panic!("{e}"));
    let target = (mesh.triangle_count() as u64 * u64::from(percent) / 100) as usize;
    // ru_maxrss only rises, and loading the input may already have set it: so the growth past
    // that is a lower bound on what simplifying holds at its peak.
    let before = run::peak_memory_bytes();
    let mut times = Vec::new();
    let mut result = Mesh::default();
    for _ in 0..=warm_runs(input) {
        // The previous result is dropped first, so it isn't counted in this run's peak.
        drop(std::mem::take(&mut result));
        let start = Instant::now();
        result = simplified(&mesh, simplifier, target);
        times.push(start.elapsed().as_secs_f64());
    }
    let peak = run::peak_memory_bytes();
    let peak_growth = peak.saturating_sub(before);
    let health = result.health();
    let closed = health.is_watertight();
    let (repaired, report) = result.repaired(&RepairOptions::default());
    let repaired_health = repaired.health();
    let distances = hausdorff::distance(&mesh, &result);
    let extent = mesh
        .bounds()
        .map(|b| b.size().iter().copied().fold(0.0f32, f32::max))
        .unwrap_or(0.0);
    println!(
        "{}",
        json!({
            "input": input,
            "simplifier": simplifier,
            "percent": percent,
            "inputTriangles": mesh.triangle_count(),
            "targetTriangles": target,
            "triangles": result.triangle_count(),
            "times": times,
            "peakGrowthAtLeastBytes": peak_growth,
            "peakBytes": peak,
            "closed": closed,
            "health": {
                "boundaryEdges": health.boundary_edges,
                "nonManifoldEdges": health.non_manifold_edges,
                "misorientedEdges": health.misoriented_edges,
                "pieces": health.components,
            },
            "closedAfterRepair": repaired_health.is_watertight(),
            "healthAfterRepair": {
                "boundaryEdges": repaired_health.boundary_edges,
                "nonManifoldEdges": repaired_health.non_manifold_edges,
                "misorientedEdges": repaired_health.misoriented_edges,
                "pieces": repaired_health.components,
            },
            "repairFilledHoles": report.filled_holes,
            "hausdorffMM": distances.hausdorff,
            "inputToSimplifiedMaxMM": distances.input_to_simplified,
            "simplifiedToInputMaxMM": distances.simplified_to_input,
            "simplifiedToInputMeanMM": distances.simplified_to_input_mean,
            "inputExtentMM": extent,
        })
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("case") {
        case(&args[1], &args[2], args[3].parse().expect("a percentage"));
        return;
    }
    let mut inputs = vec!["blob-1m", "blob-5m"];
    if std::env::var_os(meshes::GOLDEN_VARIABLE).is_some() {
        inputs.insert(0, "golden");
    } else {
        eprintln!(
            "golden input skipped: set {} to include it",
            meshes::GOLDEN_VARIABLE
        );
    }
    let mut benchmarks = Vec::new();
    eprintln!(
        "input       simplifier        target  triangles   median s   peak MB  closed  repaired  hausdorff mm"
    );
    for input in &inputs {
        for percent in TARGETS {
            for simplifier in SIMPLIFIERS {
                let r = run::in_child(&[
                    "case".into(),
                    (*input).into(),
                    simplifier.into(),
                    percent.to_string(),
                ]);
                let times: Vec<f64> = serde_json::from_value(r["times"].clone()).unwrap();
                let (cold, warm) = times.split_first().unwrap();
                let id = format!("mesh.simplify/{simplifier}[input={input},target={percent}%]");
                let summary_median = sampo3d_bench::stats::summary(warm).unwrap()["median"]
                    .as_f64()
                    .unwrap();
                eprintln!(
                    "{input:<11} {simplifier:<17} {percent:>4}%  {:>9}  {summary_median:>9.3}  {:>8.1}  {:<6}  {:<8}  {:.4}",
                    r["triangles"],
                    r["peakGrowthAtLeastBytes"].as_f64().unwrap() / 1e6,
                    r["closed"],
                    r["closedAfterRepair"],
                    r["hausdorffMM"].as_f64().unwrap(),
                );
                benchmarks.push(run::benchmark(
                    &id,
                    VERSION,
                    &[("wallClock", *cold)],
                    &[("wallClock", warm.to_vec())],
                    r,
                ));
            }
        }
    }
    let file = run::run_file("cargo-bench", benchmarks);
    let folder = std::env::var_os("SAMPO3D_BENCH_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-runs")
        });
    std::fs::create_dir_all(&folder).expect("the output folder");
    let path = folder.join("simplifier.run.json");
    std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).expect("the run file");
    eprintln!("run file: {}", path.display());
}
