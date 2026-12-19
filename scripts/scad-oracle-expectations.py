#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Turn an oracle run's expectations.json into the committed expectations, spec/scad/expectations/.

The oracle job's artifact (docs/scad/oracle.md) holds timings, logs and the runner's details,
which change on every run. The committed form keeps only what OpenSCAD said about each file, so a
rerun with the same OpenSCAD changes nothing:
  oracle.json        the OpenSCAD release (version, file, SHA-256) and back end
  <id>.json          one per rendered file, ids as the runner names them (probe/trig,
                     fixture/25-cube, corpus/gridfinity-bin-2x2): the file's SHA-256, how it was
                     rendered, exit code, ECHO, WARNING and ERROR lines in order, and the measures
                     (scad-measure's, and OpenSCAD's own --summary geometry)
Keys are sorted and numbers are written as JSON reads them back, so diffs are line by line.
cargo test -p viewportkit-scad-oracle --test expectations checks the result covers every file.

Usage: scripts/scad-oracle-expectations.py <expectations.json> [--out spec/scad/expectations]
"""

import argparse
import hashlib
import json
import shutil
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MEASURES = ("format", "parts", "triangles", "vertices", "volume", "surface", "bounds", "pieces", "watertight")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def source_hashes(entry: dict, manifest: dict) -> dict:
    """The rendered file's SHA-256, from the run, or from the tree when the run predates it."""
    if "source_sha256" in entry:
        hashes = {"source_sha256": entry["source_sha256"]}
        if entry.get("driver_sha256"):
            hashes["driver_sha256"] = entry["driver_sha256"]
        return hashes
    kind, _, name = entry["id"].partition("/")
    if kind in ("probe", "fixture"):
        return {"source_sha256": sha256(ROOT / entry["path"])}
    listed = manifest[name]
    hashes = {"source_sha256": listed["sha256"]}
    if listed.get("driver"):
        hashes["driver_sha256"] = sha256(ROOT / listed["driver"])
    return hashes


def expectation(entry: dict, manifest: dict) -> dict:
    kind, _, name = entry["id"].partition("/")
    listed = manifest.get(name, {}) if kind == "corpus" else {}
    out = {
        "id": entry["id"],
        "path": entry["path"],
        # The run's own kind; a manifest entry whose output changed since the run says so here.
        "rendered_as": entry["kind"],
        "output": listed.get("output", entry["kind"]) if kind == "corpus" else entry["kind"],
        "phase": entry.get("phase"),
        "defines": entry.get("defines", []),
        "exit_code": entry["exit_code"],
        "timed_out": entry["timed_out"],
        "echo": entry["echo"],
        "warnings": entry["warnings"],
        "errors": entry["errors"],
    }
    out.update(source_hashes(entry, manifest))
    if entry.get("driver"):
        out["driver"] = entry["driver"]
    if entry.get("trace"):
        out["trace"] = entry["trace"]
    measure = entry.get("measure")
    out["measure"] = {k: measure[k] for k in MEASURES if k in measure} if measure else None
    summary = entry.get("openscad_summary")
    out["openscad_geometry"] = summary.get("geometry") if isinstance(summary, dict) else None
    if not entry["exit_code"] == 0 and not entry["errors"]:
        # OpenSCAD's reason for a failed export isn't an ERROR line; keep its last line.
        tail = [line for line in entry.get("log_tail", []) if line.strip()]
        out["failure"] = tail[-1] if tail else None
    return out


def write_json(path: Path, value: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=1, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("run", type=Path, help="the oracle artifact's expectations.json")
    parser.add_argument("--out", type=Path, default=ROOT / "spec/scad/expectations")
    parser.add_argument("--manifest", type=Path, default=ROOT / "spec/scad/corpus.toml")
    args = parser.parse_args()

    run = json.loads(args.run.read_text(encoding="utf-8"))
    manifest = {f["id"]: f for f in tomllib.loads(args.manifest.read_text(encoding="utf-8"))["file"]}
    if args.out.exists():
        shutil.rmtree(args.out)
    openscad = run["openscad"]
    write_json(args.out / "oracle.json", {
        "about": "What OpenSCAD did with each SCAD probe, fixture and corpus file, from one oracle run "
                 "(docs/scad/oracle.md). Volume in mm³ and surface in mm², from scad-measure on the "
                 "binary STL after welding; bounds in mm; console lines in OpenSCAD's order.",
        "openscad": {k: openscad[k] for k in ("version", "binary", "sha256", "backend")},
        "runner_libc": run.get("runner", {}).get("libc"),
    })
    for entry in run["files"]:
        write_json(args.out / f"{entry['id']}.json", expectation(entry, manifest))
    print(f"scad-oracle-expectations: {len(run['files'])} files in {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
