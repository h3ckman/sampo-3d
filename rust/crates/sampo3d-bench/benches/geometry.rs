// SPDX-License-Identifier: MPL-2.0
//! The geometry kernel as Sampo3D builds it (h3ckman/sampo-3d#91): how long a big
//! boolean takes, and how long a cancel takes to land once the boolean has started.
//!
//! `cargo bench -p sampo3d-bench --bench geometry`. The run file goes to `SAMPO3D_BENCH_OUT`
//! (a folder), else `target/bench-runs/`, as `geometry.run.json`. Sampo3D's geometry runs the
//! kernel on every core on native targets (manifold-rust's `parallel`); the one-core numbers it
//! was weighed against, from this benchmark at 9262a87 with that feature off and on, are in
//! `runs/2026-12-23-mac15-10-geometry/`.
//!
//! - **The boolean:** one sphere less another, overlapping it by half its radius, with the
//!   engine Sampo3D's geometry uses (`BooleanEngine::Exact`), at four sizes up to millions of
//!   triangles. One cold run, then warm runs.
//! - **Cancel latency:** the same boolean on a worker thread with a `CancelToken::from_flag`
//!   token, as the kernel's `from_flag_set_from_another_thread_interrupts_a_boolean_in_flight`
//!   test sets it; this thread stores `true` into the flag at a share of the boolean's median
//!   time after the worker starts it, and the latency is from that store to the worker's return.
//!   Sampo3D's geometry passes a token into batches only, so a single boolean there runs to its
//!   end; this measures what the kernel would do with one.
//!
//! Measured only: no fixes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use manifold_rust::cancel::CancelToken;
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{BooleanEngine, Error, OpType};
use sampo3d_bench::run;
use serde_json::{Value, json};

const VERSION: u32 = 1;
/// A sphere's circular segments: about 33 k, 520 k, 2.1 M and 4.2 M triangles an operand (the
/// two operands together, 65 k to 8.4 M).
const SEGMENTS: [i32; 4] = [256, 1024, 2048, 2896];
const WARM: usize = 5;
/// When the cancel lands, as a share of the boolean's median time, and how often each.
const CANCEL_AT: [f64; 5] = [0.1, 0.25, 0.5, 0.75, 0.9];
const CANCEL_REPEATS: usize = 3;

fn operands(segments: i32) -> (Manifold, Manifold) {
    let a = Manifold::sphere(10.0, segments);
    let b = Manifold::sphere(10.0, segments).translate(Vec3::new(5.0, 0.0, 0.0));
    (a, b)
}

fn boolean(a: &Manifold, b: &Manifold, token: Option<&CancelToken>) -> Manifold {
    a.boolean_with_engine_and_token(b, OpType::Subtract, BooleanEngine::Exact, token)
}

fn seconds(d: Duration) -> f64 {
    d.as_secs_f64()
}

/// One cancel: the latency from the flag's store to the boolean's return, and whether the
/// boolean came back cancelled (it may finish first).
fn cancel_once(a: &Manifold, b: &Manifold, after: Duration) -> (Option<f64>, bool, f64) {
    let flag = Arc::new(AtomicBool::new(false));
    let token = CancelToken::from_flag(Arc::clone(&flag));
    let (started_tx, started_rx) = mpsc::channel();
    std::thread::scope(|s| {
        let worker = s.spawn(move || {
            started_tx
                .send(Instant::now())
                .expect("the main thread waits");
            let result = boolean(a, b, Some(&token));
            (Instant::now(), result.status())
        });
        let started = started_rx.recv().expect("the worker starts");
        std::thread::sleep((started + after).saturating_duration_since(Instant::now()));
        let stored = Instant::now();
        flag.store(true, Ordering::Relaxed);
        let (returned, status) = worker.join().expect("the worker finished");
        let total = seconds(returned - started);
        match status {
            Error::Cancelled => (
                Some(seconds(returned.saturating_duration_since(stored))),
                true,
                total,
            ),
            Error::NoError => (None, false, total),
            other => panic!("the boolean failed: {other:?}"),
        }
    })
}

fn main() {
    // Cargo passes `--bench`; nothing else is taken.
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    eprintln!("geometry benchmark: {cores} threads available");
    eprintln!(
        "{:>8} {:>10} {:>10} {:>10} {:>10} {:>12} {:>12}",
        "segments", "tris in", "tris out", "cold s", "median s", "cancel med", "cancel max"
    );
    let mut benchmarks = Vec::new();
    for segments in SEGMENTS {
        let (a, b) = operands(segments);
        let triangles_in = a.num_tri() + b.num_tri();
        let start = Instant::now();
        let first = boolean(&a, &b, None);
        let cold = seconds(start.elapsed());
        assert_eq!(first.status(), Error::NoError);
        let triangles_out = first.num_tri();
        let warm: Vec<f64> = (0..WARM)
            .map(|_| {
                let start = Instant::now();
                std::hint::black_box(boolean(&a, &b, None));
                seconds(start.elapsed())
            })
            .collect();
        let median = sampo3d_bench::stats::quantile_of(&warm, 0.5);

        let mut latencies = Vec::new();
        let mut cancels = Vec::new();
        for share in CANCEL_AT {
            for _ in 0..CANCEL_REPEATS {
                let after = Duration::from_secs_f64(median * share);
                let (latency, cancelled, total) = cancel_once(&a, &b, after);
                if let Some(l) = latency {
                    latencies.push(l);
                }
                cancels.push(json!({
                    "shareOfMedian": share,
                    "cancelAfterSeconds": seconds(after),
                    "cancelled": cancelled,
                    "latencySeconds": latency,
                    "totalSeconds": total,
                }));
            }
        }
        let (latency_median, latency_max) = if latencies.is_empty() {
            (f64::NAN, f64::NAN)
        } else {
            (
                sampo3d_bench::stats::quantile_of(&latencies, 0.5),
                latencies.iter().copied().fold(0.0, f64::max),
            )
        };
        eprintln!(
            "{segments:>8} {triangles_in:>10} {triangles_out:>10} {cold:>10.3} {median:>10.3} \
             {latency_median:>12.4} {latency_max:>12.4}"
        );
        benchmarks.push(run::benchmark(
            &format!("geometry.sphere-difference.{segments}"),
            VERSION,
            &[("booleanSeconds", cold)],
            &[
                ("booleanSeconds", warm),
                ("cancelLatencySeconds", latencies),
            ],
            json!({
                "engine": "exact",
                "parallel": cfg!(not(target_arch = "wasm32")),
                "threadsAvailable": cores,
                "segments": segments,
                "trianglesIn": triangles_in,
                "trianglesOut": triangles_out,
                "cancels": cancels,
            }),
        ));
    }
    let file: Value = run::run_file("cargo-bench", benchmarks);
    let folder = std::env::var_os("SAMPO3D_BENCH_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-runs")
        });
    std::fs::create_dir_all(&folder).expect("the run folder");
    let path = folder.join("geometry.run.json");
    std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).expect("the run file");
    eprintln!("{}", path.display());
}
