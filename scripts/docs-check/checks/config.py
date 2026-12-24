# SPDX-License-Identifier: MPL-2.0
"""A repo's `docs/layout.toml`, and the context every layout check gets.

A repo without `docs/layout.toml` gets only the checks in `checks.core`. With one, `check.py` also
runs the layout checks (`checks.layout`, `naming`, `paths`, `rulebooks`, `frozen`). The format, with
every key and its default:

    version = 1

    # Docs allowed directly in docs/ (loose).
    loose = ["README.md", "roadmap.md"]

    # Folders allowed directly in docs/ (folder). An area holds kept-current docs and needs at least
    # min_docs of them, not counting its README (area); the others have no minimum.
    areas = []
    folders = []
    min_docs = 3
    # Written docs sit at most this many folders below docs/ (depth).
    max_depth = 2

    # Asset trees: folders the folder, area, depth, name, dated and stutter checks skip, with
    # everything below them. Globs on repo-relative paths; `*` crosses folders. A dated report's
    # image folder (docs/reports/YYYY-MM-DD-topic/) is one already.
    assets = []

    # Rulebooks: every `### ` heading in them is a rule (rule). The index lists the rulebooks in
    # docs/conventions/ (rules-index); its check runs when the file exists.
    rulebooks = ["docs/conventions/*.md", "CONVENTIONS.md"]
    index = "CONVENTIONS.md"

    # Line caps by kind (cap); other docs under docs/ warn past `doc` (length).
    [caps]
    agents = 80        # AGENTS.md
    claude = 30        # CLAUDE.md, which also starts with @AGENTS.md (front-door)
    conventions = 150  # CONVENTIONS.md
    rulebook = 400     # docs/conventions/*.md
    doc = 700

    # Paths one check skips, by the check's name. Globs on repo-relative paths, as for assets.
    [exempt]
    name = ["docs/decisions/D-*.md"]

    # Checks that fail rather than warn, by name.
    fail = []

Names: loose, folder, area, depth (checks.layout); name, dated, stutter (checks.naming); docpath,
sibling (checks.paths); rule, rules-index, cap, front-door, claude-md, length (checks.rulebooks); frozen
(checks.frozen). Unknown keys and names are reported as `layout` findings, so a typo can't switch a
check off unnoticed.
"""
from __future__ import annotations

import fnmatch
import re
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

from .common import Report, git, skipped, tracked_files

LAYOUT_FILE = "docs/layout.toml"
NAMES = {"loose", "folder", "area", "depth", "name", "dated", "stutter", "docpath", "sibling",
         "rule", "rules-index", "cap", "front-door", "claude-md", "length", "frozen", "anchor"}
# A dated report's image folder and what's in it: docs/reports/YYYY-MM-DD-topic/…
REPORT_IMAGES = re.compile(r"^docs/reports/\d{4}-\d{2}-\d{2}-[^/]+/")
CAP_KEYS = {"agents": 80, "claude": 30, "conventions": 150, "rulebook": 400, "doc": 700}


@dataclass
class Layout:
    loose: list[str] = field(default_factory=lambda: ["README.md", "roadmap.md"])
    areas: list[str] = field(default_factory=list)
    folders: list[str] = field(default_factory=list)
    min_docs: int = 3
    max_depth: int = 2
    assets: list[str] = field(default_factory=list)
    rulebooks: list[str] = field(default_factory=lambda: ["docs/conventions/*.md", "CONVENTIONS.md"])
    index: str = "CONVENTIONS.md"
    caps: dict[str, int] = field(default_factory=lambda: dict(CAP_KEYS))
    exempt: dict[str, list[str]] = field(default_factory=dict)
    fail: list[str] = field(default_factory=list)

    def is_asset(self, rel: str) -> bool:
        """`rel` is an asset folder or a dated report's image folder, or sits in one."""
        return bool(REPORT_IMAGES.match(rel)) or matches(rel, self.assets)

    def is_exempt(self, name: str, rel: str) -> bool:
        """Check `name` skips `rel`."""
        return matches(rel, self.exempt.get(name, []))

    def fails(self, name: str) -> bool:
        return name in self.fail


def matches(rel: str, globs: list[str]) -> bool:
    """`rel` matches a glob, or sits in a folder that does."""
    return any(fnmatch.fnmatchcase(rel, g) or fnmatch.fnmatchcase(rel, g.rstrip("/") + "/*") for g in globs)


def load_layout(root: Path, report: Report) -> Layout | None:
    """The repo's layout, or None when it has no `docs/layout.toml` or this Python can't read it (before 3.11).
    Problems in the file are reported."""
    path = root / LAYOUT_FILE
    if not path.is_file():
        return None
    try:
        import tomllib  # Python 3.11+; repos without a layout file run on older Pythons too
    except ImportError:
        # A warning, never a failure: git clients and Xcode often run the pre-commit hook with an older
        # system Python, and CI runs these checks.
        report("layout-skipped", path, 1, "layout checks skipped: they need Python 3.11+; CI runs them")
        return None
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as e:
        report("layout", path, 1, f"can't read {LAYOUT_FILE}: {e}")
        return Layout()
    layout = Layout()
    for key, value in data.items():
        if key == "version":
            if value != 1:
                report("layout", path, 1, f"version {value!r} isn't one this check knows (1)")
        elif key == "caps":
            if not isinstance(value, dict):
                report("layout", path, 1, "caps should be a table")
                continue
            for cap, limit in value.items():
                if cap not in CAP_KEYS:
                    report("layout", path, 1, f"unknown cap '{cap}' (known: {', '.join(CAP_KEYS)})")
                elif not isinstance(limit, int) or isinstance(limit, bool):
                    report("layout", path, 1, f"cap '{cap}' should be a whole number")
                else:
                    layout.caps[cap] = limit
        elif key == "exempt":
            if not isinstance(value, dict):
                report("layout", path, 1, "exempt should be a table")
                continue
            for name, globs in value.items():
                if name not in NAMES:
                    report("layout", path, 1, f"exempt names an unknown check '{name}'")
                elif strings(globs):
                    layout.exempt[name] = globs
                else:
                    report("layout", path, 1, f"exempt.{name} should be a list of strings")
        elif key in ("min_docs", "max_depth"):
            if isinstance(value, int) and not isinstance(value, bool):
                setattr(layout, key, value)
            else:
                report("layout", path, 1, f"{key} should be a whole number")
        elif key == "index":
            if isinstance(value, str):
                layout.index = value
            else:
                report("layout", path, 1, "index should be a string")
        elif key in ("loose", "areas", "folders", "assets", "rulebooks", "fail"):
            if not strings(value):
                report("layout", path, 1, f"{key} should be a list of strings")
                continue
            if key == "fail":
                for name in value:
                    if name not in NAMES:
                        report("layout", path, 1, f"fail names an unknown check '{name}'")
            setattr(layout, key, value)
        else:
            report("layout", path, 1, f"unknown key '{key}' in {LAYOUT_FILE}")
    return layout


def strings(value) -> bool:
    return isinstance(value, list) and all(isinstance(v, str) for v in value)


@dataclass
class Context:
    """What a layout check gets. Paths are repo-relative POSIX strings."""
    root: Path
    layout: Layout
    texts: dict[str, list[str]]          # every Markdown file the check reads, by path
    files: list[str]                     # every file git tracks (or would), outside skipped folders
    changed: list[str] | None = None     # with --staged or --since
    staged: bool = False
    since: str | None = None
    exempt_length: list[str] = field(default_factory=list)  # check.py's --exempt globs, for length

    def lines(self, rel: str) -> list[str]:
        if rel not in self.texts:
            try:
                self.texts[rel] = (self.root / rel).read_text(encoding="utf-8", errors="replace").splitlines()
            except OSError:
                self.texts[rel] = []
        return self.texts[rel]

    def docs_files(self) -> list[str]:
        """Every file under docs/."""
        return [f for f in self.files if f.startswith("docs/")]

    def siblings_home(self) -> Path:
        """The folder the repo's siblings are cloned in: beside the main checkout, also from a worktree."""
        try:
            common = Path(git(self.root, "rev-parse", "--path-format=absolute", "--git-common-dir").strip())
            return common.parent.parent
        except (OSError, subprocess.CalledProcessError):
            return self.root.parent


def all_files(root: Path) -> list[str]:
    files = tracked_files(root)
    if files is None:
        files = [p for p in root.rglob("*") if p.is_file()]
    keep = []
    for f in files:
        rel = f.relative_to(root)
        if not skipped(rel.parts[:-1]) and f.is_file():
            keep.append(rel.as_posix())
    return sorted(keep)
