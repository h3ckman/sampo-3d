#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Render every SCAD probe, fixture and corpus file with OpenSCAD, and record what it did.

The SCAD oracle (docs/scad/oracle.md) runs this in CI only, on Linux, with OpenSCAD as a black
box: never on a Mac and never in an app. For each file it renders a binary STL with the Manifold
back end (or, for an echo-only file, an .echo file), keeps the ECHO, WARNING and ERROR lines in
order, measures the mesh with scad-measure, and times the render. Everything goes into
<out>/expectations.json; the meshes go into <out>/meshes/.

Which files:
  spec/scad/probe/*.scad      the numbers probe (names starting with "_" are helpers)
  spec/scad/fixtures/*.scad   our own fixtures
  corpus files with render = true in spec/scad/corpus.toml, fetched first by
  scripts/scad-oracle-fetch.py into --cache
How each file is rendered (its "kind"): "geometry" to binary STL, measured by scad-measure; "echo"
to an .echo file, for files that draw nothing; "2d" to SVG, for files whose top level is 2D,
measured only by OpenSCAD's own --summary. Our files say "// Oracle: echo" or "// Oracle: 2d" in
their header; corpus entries say output = "echo" or "2d" in the manifest.

Besides the renders, the report holds runner_math: the runner's own C math library (through
Python's math module) on the inputs the numbers probe uses, so OpenSCAD's numbers can be compared
with the platform's (docs/scad/oracle.md).

Usage: scripts/scad-oracle-run.py --openscad PATH --measure PATH --out DIR
         [--cache DIR] [--manifest FILE] [--timeout SECONDS] [--only ID,ID...]
Exit status: 0 when expectations.json is written (a file that fails to render is a result, not
a failure), 1 when OpenSCAD or scad-measure can't run at all, 2 on a usage error.
"""

import argparse
import datetime
import hashlib
import json
import math
import os
import platform
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MESSAGE_KINDS = (("ECHO:", "echo"), ("WARNING:", "warnings"), ("DEPRECATED:", "warnings"),
                 ("ERROR:", "errors"), ("TRACE:", "trace"))


def header_field(path: Path, name: str) -> str | None:
    """The value of a "// Name: value" line among the file's leading comments."""
    pattern = re.compile(rf"^//\s*{re.escape(name)}:\s*(.+?)\s*$", re.IGNORECASE)
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("//"):
            break
        match = pattern.match(line)
        if match:
            return match.group(1)
    return None


def our_files(folder: Path, prefix: str) -> list[dict]:
    entries = []
    for path in sorted(folder.glob("*.scad")):
        if path.name.startswith("_"):
            continue
        kind = (header_field(path, "Oracle") or "geometry").lower()
        entries.append({
            "id": f"{prefix}/{path.stem}",
            "file": path,
            "path": str(path.relative_to(ROOT)),
            "kind": kind,
            "phase": header_field(path, "Phase"),
            "defines": [],
            "library_path": None,
            "source_sha256": sha256(path),
        })
    return entries


def corpus_files(manifest_path: Path, cache: Path) -> list[dict]:
    manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
    entries = []
    for entry in manifest["file"]:
        if not entry.get("render"):
            continue
        source_root = cache / entry["source"]
        driver = entry.get("driver")
        entries.append({
            "id": f"corpus/{entry['id']}",
            "file": ROOT / driver if driver else source_root / entry["path"],
            "path": f"{entry['source']}/{entry['path']}",
            "driver": driver,
            "kind": entry.get("output", "geometry"),
            "phase": entry.get("phase"),
            "defines": entry.get("defines", []),
            "library_path": source_root,
            "source_sha256": entry["sha256"],
            "driver_sha256": sha256(ROOT / driver) if driver else None,
        })
    return entries


def sort_messages(lines: list[str]) -> dict:
    messages = {"echo": [], "warnings": [], "errors": [], "trace": []}
    for line in lines:
        for prefix, kind in MESSAGE_KINDS:
            if line.startswith(prefix):
                messages[kind].append(line)
                break
    return messages


def render(entry: dict, args: argparse.Namespace, work: Path, meshes: Path) -> dict:
    work.mkdir(parents=True, exist_ok=True)
    kind = entry["kind"]
    echo_only = kind == "echo"
    output = work / {"echo": "out.echo", "2d": "out.svg"}.get(kind, "out.stl")
    summary = work / "summary.json"
    command = [str(args.openscad), "--backend", "Manifold", "-o", str(output)]
    if kind == "geometry":
        command += ["--export-format", "binstl"]
    if not echo_only:
        command += ["--summary", "all", "--summary-file", str(summary)]
    for define in entry["defines"]:
        command += ["-D", define]
    command.append(str(entry["file"]))
    env = dict(os.environ, QT_QPA_PLATFORM="offscreen")
    if entry["library_path"]:
        env["OPENSCADPATH"] = str(entry["library_path"])

    result = {key: entry[key] for key in ("id", "path", "kind", "phase", "defines", "source_sha256")}
    if entry.get("driver"):
        result["driver"] = entry["driver"]
        result["driver_sha256"] = entry["driver_sha256"]
    started = time.monotonic()
    try:
        run = subprocess.run(command, cwd=entry["file"].parent, env=env, capture_output=True,
                             text=True, errors="replace", timeout=args.timeout)
        exit_code, stdout, stderr, timed_out = run.returncode, run.stdout, run.stderr, False
    except subprocess.TimeoutExpired as expired:
        exit_code, timed_out = None, True
        stdout = expired.stdout.decode(errors="replace") if isinstance(expired.stdout, bytes) else (expired.stdout or "")
        stderr = expired.stderr.decode(errors="replace") if isinstance(expired.stderr, bytes) else (expired.stderr or "")
    result["render_seconds"] = round(time.monotonic() - started, 3)
    result["exit_code"] = exit_code
    result["timed_out"] = timed_out

    console = (stderr + stdout).splitlines()
    if echo_only and output.is_file():
        result.update(sort_messages(output.read_text(encoding="utf-8", errors="replace").splitlines()))
        console_messages = sort_messages(console)
        for kind in ("warnings", "errors"):
            if not result[kind]:
                result[kind] = console_messages[kind]
    else:
        result.update(sort_messages(console))
    result["log_tail"] = console[-40:]

    result["measure"] = None
    if kind == "2d" and exit_code == 0 and output.is_file():
        shutil.copyfile(output, meshes / (entry["id"].replace("/", "__") + ".svg"))
    if kind == "geometry" and exit_code == 0 and output.is_file():
        stored = meshes / (entry["id"].replace("/", "__") + ".stl")
        shutil.copyfile(output, stored)
        measured = subprocess.run([str(args.measure), str(output)], capture_output=True, text=True)
        if measured.returncode == 0:
            result["measure"] = json.loads(measured.stdout)
        else:
            result["measure_error"] = measured.stderr.strip()
    result["openscad_summary"] = None
    if summary.is_file():
        try:
            result["openscad_summary"] = json.loads(summary.read_text(encoding="utf-8"))
        except json.JSONDecodeError:
            result["openscad_summary"] = summary.read_text(encoding="utf-8", errors="replace")
    return result


def runner_math() -> list[dict]:
    """The runner's C math library on the probe's inputs, as hex bits, for comparison."""
    def bits(x: float) -> str:
        return struct.pack(">d", x).hex()
    angles = [15, 30, 45, 60, 75, 1, 0.5, 0.1, 1 / 3, 1e-10, 89.999999, 90.000001, 1e6 + 30, 1e15 + 90,
              1e16, 9007199254740992, 179.99999999999997, 360 * 1e10 + 45]
    cases = []
    for a in angles:
        for name, radians in (("naive", a * math.pi / 180),
                              ("reduced", (math.fmod(a, 360.0) - 90.0 * round(math.fmod(a, 360.0) / 90.0)) * math.pi / 180)):
            for fn in ("sin", "cos", "tan"):
                cases.append({"fn": fn, "degrees": a, "radians": name, "args": [bits(radians)],
                              "result": bits(getattr(math, fn)(radians))})
    def add(fn, *xs):
        try:
            value = {"exp": math.exp, "log": math.log, "log10": math.log10, "sqrt": math.sqrt,
                     "pow": math.pow, "asin": math.asin, "acos": math.acos, "atan": math.atan}[fn](*xs)
            cases.append({"fn": fn, "args": [bits(x) for x in xs], "result": bits(value)})
        except (ValueError, OverflowError) as error:
            cases.append({"fn": fn, "args": [bits(x) for x in xs], "error": str(error)})
    for x in (1.0, -1.0, 0.5, 2.0, 709.0, -745.0):
        add("exp", x)
    for x in (2.0, 10.0, 1000.0, 1e-300, 5e-324):
        add("log", x)
        add("log10", x)
    for b, e in ((2.0, 0.5), (10.0, -1.0), (10.0, 22.0), (10.0, 23.0), (1.0000001, 1e7), (2.0, -1074.0)):
        add("pow", b, e)
    for x in (0.5, math.sqrt(2) / 2, math.sqrt(3) / 2, 1.5 / 3):
        add("asin", x)
        add("acos", x)
        add("atan", x)
    return cases


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def step_summary(report: dict) -> str:
    lines = [f"## SCAD oracle: {report['openscad']['version']}", "",
             "| File | Exit | Seconds | Volume | Surface | Pieces | Echo | Warnings | Errors |",
             "|---|---|---|---|---|---|---|---|---|"]
    for f in report["files"]:
        m = f.get("measure") or {}
        volume = f"{m['volume']:.6g}" if "volume" in m else ""
        surface = f"{m['surface']:.6g}" if "surface" in m else ""
        exit_text = "timeout" if f["timed_out"] else str(f["exit_code"])
        lines.append(f"| {f['id']} | {exit_text} | {f['render_seconds']} | {volume} | {surface} | "
                     f"{m.get('pieces', '')} | {len(f['echo'])} | {len(f['warnings'])} | {len(f['errors'])} |")
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--openscad", type=Path, required=True)
    parser.add_argument("--measure", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, default=ROOT / "spec/scad/corpus.toml")
    default_cache = os.environ.get("SCAD_CORPUS_CACHE") or str(Path(tempfile.gettempdir()) / "scad-corpus")
    parser.add_argument("--cache", type=Path, default=Path(default_cache))
    parser.add_argument("--timeout", type=int, default=600, help="seconds per file")
    parser.add_argument("--only", default="", help="comma-separated ids")
    args = parser.parse_args()
    # Each render runs in its file's folder, so paths given relative to here are made absolute.
    args.openscad = args.openscad.resolve() if args.openscad.exists() else args.openscad
    args.measure = args.measure.resolve()
    args.out = args.out.resolve()
    args.cache = args.cache.resolve()

    try:
        version = subprocess.run([str(args.openscad), "--version"], capture_output=True, text=True,
                                 env=dict(os.environ, QT_QPA_PLATFORM="offscreen"), timeout=120)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"scad-oracle-run: OpenSCAD doesn't run: {error}", file=sys.stderr)
        return 1
    version_text = (version.stdout + version.stderr).strip().splitlines()
    if version.returncode != 0 or not version_text:
        print(f"scad-oracle-run: OpenSCAD --version failed: {version.stderr}", file=sys.stderr)
        return 1
    if not args.measure.is_file():
        print(f"scad-oracle-run: no scad-measure at {args.measure}", file=sys.stderr)
        return 1

    entries = (our_files(ROOT / "spec/scad/probe", "probe")
               + our_files(ROOT / "spec/scad/fixtures", "fixture")
               + corpus_files(args.manifest, args.cache))
    wanted = {i for i in args.only.split(",") if i}
    if wanted:
        entries = [e for e in entries if e["id"] in wanted]

    meshes = args.out / "meshes"
    meshes.mkdir(parents=True, exist_ok=True)
    files = []
    with tempfile.TemporaryDirectory(prefix="scad-oracle-") as scratch:
        for index, entry in enumerate(entries, 1):
            print(f"[{index}/{len(entries)}] {entry['id']}", flush=True)
            files.append(render(entry, args, Path(scratch) / str(index), meshes))

    report = {
        "about": "What OpenSCAD did with each SCAD probe, fixture and corpus file (docs/scad/oracle.md). "
                 "Volume in cubic millimetres, surface in square millimetres, bounds in millimetres, "
                 "measured by scad-measure on the binary STL after welding; echo, warnings and errors "
                 "in OpenSCAD's order; render_seconds is wall time on the runner.",
        "openscad": {
            "version": version_text[0],
            "binary": os.environ.get("OPENSCAD_RELEASE_FILE", str(args.openscad)),
            "sha256": os.environ.get("OPENSCAD_RELEASE_SHA256", ""),
            "backend": "Manifold",
        },
        "generated": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
        "runner": {"platform": platform.platform(), "machine": platform.machine(),
                   "libc": " ".join(platform.libc_ver())},
        "manifest_sha256": sha256(args.manifest),
        "files": files,
        "runner_math": runner_math(),
    }
    (args.out / "expectations.json").write_text(json.dumps(report, indent=1, ensure_ascii=False) + "\n",
                                                encoding="utf-8")
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary_path:
        with open(summary_path, "a", encoding="utf-8") as summary:
            summary.write(step_summary(report))
    failed = [f["id"] for f in files if f["timed_out"] or f["exit_code"] != 0]
    print(f"scad-oracle-run: {len(files)} files, {len(failed)} didn't render cleanly: {', '.join(failed) or 'none'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
