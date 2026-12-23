// SPDX-License-Identifier: MPL-2.0
//! The run file in PerfKit's shape (`"schema": 1`, Part 2 of forge's PerfKit plan,
//! <https://github.com/h3ckman/forge/blob/main/docs/plans/perfkit.md>), the machine's fingerprint,
//! peak memory, and running each case in a child process.

use std::process::Command;

use serde_json::{Value, json};

/// The most memory this process has held at once, in bytes (`ru_maxrss`).
pub fn peak_memory_bytes() -> u64 {
    // SAFETY: getrusage writes one rusage struct for this process.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    let raw = usage.ru_maxrss as u64;
    // macOS reports bytes, Linux kibibytes.
    if cfg!(target_vendor = "apple") {
        raw
    } else {
        raw * 1024
    }
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The machine's load average now (1, 5 and 15 minutes), as `sysctl` prints it.
pub fn load_average() -> Value {
    json!(output("sysctl", &["-n", "vm.loadavg"]).unwrap_or_else(|| "unknown".into()))
}

/// The environment block: the fingerprint (model, OS, runtime, arch, build), versions and the
/// commit, with `-dirty` for uncommitted changes (it panics when git can't say). Thermal state,
/// low power and charging aren't read on a Mac host: they're recorded as unknown.
pub fn environment() -> Value {
    let model = output("sysctl", &["-n", "hw.model"]).unwrap_or_else(|| "unknown".into());
    let os = match output("sw_vers", &["-productVersion"]) {
        Some(v) => format!("macOS {v}"),
        None => output("uname", &["-sr"]).unwrap_or_else(|| "unknown".into()),
    };
    let cpu =
        output("sysctl", &["-n", "machdep.cpu.brand_string"]).unwrap_or_else(|| "unknown".into());
    // The commit the numbers belong to, and whether the checkout had changes on top of it. A run
    // file that can't say is refused: git must answer.
    let mut commit = output("git", &["rev-parse", "--short", "HEAD"])
        .expect("git rev-parse HEAD failed: a run file must name its commit");
    let status = output("git", &["status", "--porcelain"])
        .expect("git status failed: a run file must say whether the checkout was clean");
    if !status.is_empty() {
        commit.push_str("-dirty");
    }
    json!({
        "fingerprint": {
            "model": model,
            "os": os,
            "runtime": "host",
            "arch": std::env::consts::ARCH,
            "build": if cfg!(debug_assertions) { "debug" } else { "release" },
            "renderer": "none",
            "cpu": cpu,
        },
        "versions": { "sampo-3d": env!("CARGO_PKG_VERSION"), "commit": commit },
        // The machine's load when the run started (1, 5 and 15 minutes): numbers taken under
        // other work's load aren't comparable.
        "loadAverage": load_average(),
        "thermal": "unknown",
        "lowPower": "unknown",
        "charging": "unknown",
    })
}

/// One benchmark's entry: `cold` is the first run's metrics, `samples` the warm runs', and
/// `extra` anything else measured (quality, sizes).
pub fn benchmark(
    id: &str,
    version: u32,
    cold: &[(&str, f64)],
    samples: &[(&str, Vec<f64>)],
    extra: Value,
) -> Value {
    let cold: serde_json::Map<String, Value> = cold
        .iter()
        .map(|(k, v)| ((*k).to_owned(), json!(v)))
        .collect();
    let mut summary = serde_json::Map::new();
    let mut sample_map = serde_json::Map::new();
    for (name, values) in samples {
        sample_map.insert((*name).to_owned(), json!(values));
        if let Some(s) = crate::stats::summary(values) {
            summary.insert((*name).to_owned(), s);
        }
    }
    json!({
        "id": id,
        "version": version,
        "cold": cold,
        "samples": sample_map,
        "summary": summary,
        "measures": extra,
    })
}

/// The whole run file.
pub fn run_file(runner: &str, benchmarks: Vec<Value>) -> Value {
    json!({ "schema": 1, "runner": runner, "environment": environment(), "benchmarks": benchmarks })
}

/// Runs this same executable with `args` and reads the one JSON line it prints last.
pub fn in_child(args: &[String]) -> Value {
    let me = std::env::current_exe().expect("this executable's path");
    let out = Command::new(me)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("couldn't run a case {args:?}: {e}"));
    if !out.status.success() {
        panic!(
            "case {args:?} failed: {}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text
        .lines()
        .last()
        .unwrap_or_else(|| panic!("case {args:?} printed nothing"));
    serde_json::from_str(line).unwrap_or_else(|e| panic!("case {args:?} printed {line:?}: {e}"))
}
