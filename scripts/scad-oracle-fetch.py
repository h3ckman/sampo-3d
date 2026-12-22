#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Fetch the SCAD corpus by its manifest into a cache, and check every SHA-256.

Each source in spec/scad/corpus.toml is fetched at its pinned commit: a "git" source as a shallow
fetch of that one commit (its includes come with it), a "raw" source one listed file at a time.
Then the source's licence file and every listed file are hashed and compared with the manifest.
Nothing fetched is ever committed (docs/scad/oracle.md).

Usage: scripts/scad-oracle-fetch.py [--manifest spec/scad/corpus.toml] [--cache DIR]
  --cache defaults to $SCAD_CORPUS_CACHE, else $TMPDIR/scad-corpus.
Exit status: 0 when every file is present and matches, 1 when one doesn't, 2 on a usage error.
"""

import argparse
import hashlib
import os
import subprocess
import sys
import tempfile
import tomllib
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RAW_URL = "https://raw.githubusercontent.com/{owner_repo}/{commit}/{path}"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 16), b""):
            digest.update(block)
    return digest.hexdigest()


def git(*args: str, cwd: Path) -> str:
    result = subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True)
    return result.stdout.strip()


def fetch_git(source: dict, folder: Path) -> None:
    commit = source["commit"]
    if (folder / ".git").is_dir():
        try:
            if git("rev-parse", "HEAD", cwd=folder) == commit:
                return
        except subprocess.CalledProcessError:
            pass
    folder.mkdir(parents=True, exist_ok=True)
    if not (folder / ".git").is_dir():
        git("init", "--quiet", cwd=folder)
    git("fetch", "--quiet", "--depth", "1", source["repository"] + ".git", commit, cwd=folder)
    git("-c", "advice.detachedHead=false", "checkout", "--quiet", "--force", "FETCH_HEAD", cwd=folder)
    head = git("rev-parse", "HEAD", cwd=folder)
    if head != commit:
        raise RuntimeError(f"{source['id']}: fetched {head}, not {commit}")


def fetch_raw(source: dict, files: list, folder: Path) -> None:
    owner_repo = source["repository"].removeprefix("https://github.com/")
    for entry in files:
        target = folder / entry["path"]
        if target.is_file() and sha256(target) == entry["sha256"]:
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        url = RAW_URL.format(owner_repo=owner_repo, commit=source["commit"], path=entry["path"])
        with urllib.request.urlopen(url, timeout=60) as response:
            data = response.read()
        target.write_bytes(data)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--manifest", type=Path, default=ROOT / "spec/scad/corpus.toml")
    default_cache = os.environ.get("SCAD_CORPUS_CACHE") or str(Path(tempfile.gettempdir()) / "scad-corpus")
    parser.add_argument("--cache", type=Path, default=Path(default_cache))
    args = parser.parse_args()

    manifest = tomllib.loads(args.manifest.read_text(encoding="utf-8"))
    sources = {s["id"]: s for s in manifest["source"]}
    files = manifest["file"]
    problems = []

    for entry in files:
        if entry["source"] not in sources:
            problems.append(f"{entry['id']}: unknown source {entry['source']}")

    for source_id, source in sources.items():
        folder = args.cache / source_id
        mine = [f for f in files if f["source"] == source_id]
        try:
            if source["fetch"] == "git":
                fetch_git(source, folder)
            elif source["fetch"] == "raw":
                fetch_raw(source, mine, folder)
            else:
                problems.append(f"{source_id}: unknown fetch {source['fetch']!r}")
                continue
        except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
            detail = getattr(error, "stderr", None) or error
            problems.append(f"{source_id}: fetch failed: {detail}")
            continue
        if "licence_file" in source:
            licence = folder / source["licence_file"]
            if not licence.is_file():
                problems.append(f"{source_id}: no licence file {source['licence_file']}")
            elif sha256(licence) != source["licence_sha256"]:
                problems.append(f"{source_id}: {source['licence_file']} changed; read it again")
        for entry in mine:
            path = folder / entry["path"]
            if not path.is_file():
                problems.append(f"{entry['id']}: missing {entry['path']}")
                continue
            actual = sha256(path)
            if actual != entry["sha256"]:
                problems.append(f"{entry['id']}: {entry['path']} has SHA-256 {actual}, not {entry['sha256']}")
            else:
                print(f"ok    {entry['id']:28} {source_id}/{entry['path']}")

    for problem in problems:
        print(f"FAIL  {problem}", file=sys.stderr)
    print(f"scad-oracle-fetch: {len(files)} files in {args.cache}, {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
