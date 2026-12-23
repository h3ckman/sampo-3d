# SPDX-License-Identifier: MPL-2.0
"""The checks every repo gets: links and their section anchors, merge markers, length, status lines,
indexes, drift, README status, and related docs."""
from __future__ import annotations

import fnmatch
import json
import os
import re
import urllib.parse
from pathlib import Path

from .common import Report, prose_lines, strip_code

FAIL = {"link", "conflict"}
DEFAULT_EXEMPT = ["docs/LICENSE*", "docs/templates/*"]
FROZEN = ("docs/reports/", "docs/plans/done/", "docs/templates/")
LINK = re.compile(r"!?\[[^\]]*\]\(\s*(<[^>]*>|[^)\s]+)(?:\s+\"[^\"]*\")?\s*\)")
REF_DEF = re.compile(r"^\s{0,3}\[[^\]]+\]:\s*(\S+)")
STATUS = re.compile(r"^\s*(?:\*\*|_)?\s*Status\s*:", re.IGNORECASE)
OUTCOME = re.compile(r"^\s*(?:\*\*|_)?\s*Outcome\s*:", re.IGNORECASE)
FINISHED = re.compile(r"^(done|finished|landed|completed?|superseded|abandoned|dropped)\b", re.IGNORECASE)
GENERATED = re.compile(r"\bgenerated\b", re.IGNORECASE)
CONFLICT = re.compile(r"^(<{7}|>{7})( |$)")
HEADING = re.compile(r"^\s{0,3}(#{1,6})\s+(.*?)(?:\s+#+)?\s*$")
SETEXT = re.compile(r"^\s{0,3}(=+|-+)\s*$")
HTML_ID = re.compile(r"<[a-z][^>]*\b(?:id|name)\s*=\s*[\"']([^\"']+)[\"']", re.IGNORECASE)
MD_LINK = re.compile(r"!?\[([^\]]*)\]\([^)]*\)")
TAG = re.compile(r"<[^>]+>")
README_STATUS = re.compile(r"^\s*(?:>\s*)?(?:\*\*|_)?\s*Status\b", re.IGNORECASE)
DECISION_ID = re.compile(r"^([A-Z]+-\d+)")
INDEX_FILES = {"README.md", "questions.md"}
# Top folders whose second level is a package or module that docs refer to by name.
PACKAGE_ROOTS = {"Packages", "Sources", "engines", "crates", "Extensions", "Examples", "services", "infra", "tools", "spec", "design"}
# File names too common to say which doc a change belongs to.
COMMON_NAMES = {"Package.swift", "Package.resolved", "Cargo.toml", "Cargo.lock", "main.swift", "Info.plist",
                "project.pbxproj", "LICENSE", "NOTICE.md", ".gitignore", ".gitattributes", "lib.rs", "mod.rs",
                "CHANGELOG.md", "README.md", "AGENTS.md", "CLAUDE.md"}


def link_targets(lines: list[str], same_doc: bool = False) -> list[tuple[int, str]]:
    """Relative link targets in a doc's prose, with their line numbers, as written; with same_doc,
    links to a section of the same doc (`#part`) too."""
    found = []
    for n, line in strip_code(lines):
        targets = [m.group(1) for m in LINK.finditer(line)]
        ref = REF_DEF.match(line)
        if ref:
            targets.append(ref.group(1))
        for target in targets:
            target = target.strip("<>").strip()
            if not target or "<" in target or "{" in target:
                continue  # placeholders in templates and examples
            if target.startswith("#") and same_doc:
                found.append((n, target))
                continue
            if re.match(r"^[a-z][a-z0-9+.-]*:", target, re.IGNORECASE) or target.startswith(("#", "//")):
                continue  # web links, mailto:, anchors
            found.append((n, target))
    return found


def resolve(root: Path, path: Path, file_part: str) -> Path:
    resolved = (root / file_part.lstrip("/")) if file_part.startswith("/") else (path.parent / file_part)
    return Path(os.path.normpath(resolved))


def slug(heading: str) -> str:
    """The anchor GitHub gives a heading: its text without links' targets, HTML tags and punctuation,
    lowercased, with each space a hyphen."""
    text = TAG.sub("", MD_LINK.sub(r"\1", heading)).lower()
    return re.sub(r"[^\w\- ]", "", text).replace(" ", "-")


def anchors(lines: list[str]) -> set[str]:
    """The section anchors a doc has: its headings' slugs (a repeated one gets -1, -2, as on GitHub)
    and the ids of its HTML tags."""
    found: set[str] = set()
    counts: dict[str, int] = {}

    def add(heading: str) -> None:
        base = slug(heading)
        n = counts.get(base, 0)
        counts[base] = n + 1
        found.add(f"{base}-{n}" if n else base)

    prose = prose_lines(lines)
    for i, (n, line) in enumerate(prose):
        found.update(HTML_ID.findall(line))
        m = HEADING.match(line)
        if m:
            add(m.group(2))
            continue
        prev = prose[i - 1] if i else None
        if (SETEXT.match(line) and prev and prev[0] == n - 1 and prev[1].strip()
                and not re.match(r"\s*([-*+>|]|\d+[.)])\s", prev[1]) and not HEADING.match(prev[1])):
            add(prev[1].strip())
    return found


def check_links(root: Path, path: Path, lines: list[str], report: Report,
                cache: dict[Path, set[str]] | None = None) -> None:
    """Relative links point at files that exist, and a link to a section of a Markdown file in this
    repo (`file.md#part`, `#part`) at a heading or id that file has."""
    cache = {} if cache is None else cache
    for n, target in link_targets(lines, same_doc=True):
        file_part, _, fragment = target.split("?", 1)[0].partition("#")
        resolved = resolve(root, path, file_part) if file_part else path
        try:
            resolved.relative_to(root)
        except ValueError:
            continue  # another repo beside this one; checks.paths looks at those
        if file_part and not resolved.exists():
            if not pulled_image(path, file_part):
                report("link", path, n, f"broken link: {target}")
            continue
        if not fragment or resolved.suffix.lower() != ".md" or not resolved.is_file():
            continue
        if resolved not in cache:
            text = lines if resolved == path else resolved.read_text(encoding="utf-8", errors="replace").splitlines()
            cache[resolved] = anchors(text)
        if urllib.parse.unquote(fragment).lower() not in cache[resolved]:
            report("anchor", path, n, f"no section #{fragment} in {resolved.relative_to(root).as_posix()}: {target}")


def pulled_image(path: Path, target: str) -> bool:
    """An image a build pulls from another repo, listed in an `images.json` beside the doc (docs/pitch)."""
    manifest = path.parent / "images.json"
    if not target.startswith("images/") or not manifest.exists():
        return False
    try:
        entries = json.loads(manifest.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False
    return any(isinstance(e, dict) and e.get("file") == target.removeprefix("images/") for e in entries)


def status_value(lines: list[str]) -> tuple[int, str] | None:
    for i, line in enumerate(lines[:15]):
        if STATUS.match(line):
            return i + 1, line.split(":", 1)[1].lstrip("*_ \t")
    return None


def first_word(text: str) -> str:
    m = re.match(r"[A-Za-z-]+", text.strip(" *_"))
    return m.group(0).lower() if m else ""


def check_file(root: Path, path: Path, lines: list[str], args, report: Report, length: bool = True,
               anchor_cache: dict[Path, set[str]] | None = None) -> None:
    """Links and merge markers in every doc; length, status and outcome lines under docs/.

    `length` is off when the repo's layout file sets caps by kind (checks.rulebooks)."""
    rel = path.relative_to(root).as_posix()
    check_links(root, path, lines, report, anchor_cache)
    for n, line in strip_code(lines):
        if CONFLICT.match(line):
            report("conflict", path, n, "merge marker left in the file")
            break

    if not rel.startswith("docs/"):
        return
    if (length and len(lines) > args.max_lines and not any(fnmatch.fnmatch(rel, g) for g in args.exempt)
            and not any(GENERATED.search(line) for line in lines[:6])):
        report("length", path, 1, f"{len(lines)} lines, over {args.max_lines} (the rule's limit is about 1000): split it or move history out")

    parts = rel.split("/")
    is_plan = len(parts) >= 3 and parts[1] == "plans" and path.name not in INDEX_FILES
    is_decision = len(parts) == 3 and parts[1] == "decisions" and path.name not in INDEX_FILES
    if not (is_plan or is_decision):
        return
    status = status_value(lines)
    if status is None:
        report("status", path, 1, f"{'plan' if is_plan else 'decision'} has no status line near the top (e.g. **Status:** in progress)")
        return
    if is_plan:
        in_done = len(parts) >= 4 and parts[2] == "done"
        if not in_done and FINISHED.match(status[1]):
            report("plan-done", path, status[0], "status says finished: add an **Outcome:** line and git mv it to docs/plans/done/")
        if in_done and not any(OUTCOME.match(line) for line in lines[:20]):
            report("outcome", path, 1, "finished plan has no **Outcome:** line near the top")


def check_indexes(root: Path, texts: dict[str, list[str]], report: Report) -> dict[str, str]:
    """Decisions and plans against their READMEs. Returns each decision's status word by id."""
    statuses: dict[str, str] = {}
    index = texts.get("docs/decisions/README.md")
    for rel, lines in texts.items():
        parts = rel.split("/")
        if len(parts) != 3 or parts[1] != "decisions" or parts[2] in INDEX_FILES:
            continue
        m = DECISION_ID.match(parts[2])
        status = status_value(lines)
        if m and status:
            statuses[m.group(1)] = first_word(status[1])
        if index is None:
            continue
        rows = [line for line in index if f"]({parts[2]})" in line]
        if not rows:
            report("index", root / rel, 1, "not listed in docs/decisions/README.md")
        elif status:
            cells = [c.strip() for c in rows[0].split("|")]
            row_status = first_word(cells[-3]) if len(cells) >= 5 else ""
            if row_status and row_status != first_word(status[1]):
                report("index", root / rel, status[0], f"status is '{first_word(status[1])}' here but '{row_status}' in docs/decisions/README.md")
    plans = texts.get("docs/plans/README.md")
    if plans is not None:
        listed = "\n".join(plans)
        for rel in texts:
            parts = rel.split("/")
            if len(parts) == 3 and parts[1] == "plans" and parts[2] not in INDEX_FILES and f"({parts[2]})" not in listed:
                report("index", root / rel, 1, "not listed in docs/plans/README.md")
    return statuses


def check_drift(root: Path, texts: dict[str, list[str]], statuses: dict[str, str], report: Report) -> None:
    settled = [i for i, s in statuses.items() if s and s != "proposed"]
    if not settled:
        return
    pattern = re.compile(r"\b(" + "|".join(map(re.escape, settled)) + r")\b\s*[,(]?\s*proposed\b", re.IGNORECASE)
    for rel, lines in texts.items():
        if rel.startswith(FROZEN):
            continue
        for n, line in strip_code(lines):
            m = pattern.search(line)
            if m:
                report("drift", root / rel, n, f"calls {m.group(1)} proposed; its file says {statuses[m.group(1)]}")


def check_changes(root: Path, texts: dict[str, list[str]], changed: list[str], report: Report) -> None:
    code = [p for p in changed if not p.endswith(".md")]
    if not code:
        return
    touched = set(changed)
    mentions: dict[str, list[str]] = {}
    searchable = {rel: "\n".join(lines) for rel, lines in texts.items()
                  if (rel.startswith("docs/") or rel == "README.md") and not rel.startswith(FROZEN)}
    for path in code:
        parts = path.split("/")
        keys = {path}
        if len(parts) > 2:
            keys.add("/".join(parts[:-1]) + "/")  # its own folder
        if len(parts) > 2 and parts[0] in PACKAGE_ROOTS:
            keys.add("/".join(parts[:2]))  # its package, e.g. Packages/PrinterKit
        if parts[-1] not in COMMON_NAMES and "." in parts[-1]:
            keys.add(parts[-1])
        for rel, text in searchable.items():
            if rel not in touched and any(k in text for k in keys):
                mentions.setdefault(rel, []).append(path)
    for rel, paths in sorted(mentions.items()):
        shown = ", ".join(paths[:3]) + (f" and {len(paths) - 3} more" if len(paths) > 3 else "")
        report("related", root / rel, 1, f"mentions changed {shown}; does it need an update?")


def check_readme(root: Path, texts: dict[str, list[str]], report: Report) -> None:
    """A README says what the thing is and how to use it, not how far along it is."""
    for n, line in enumerate(texts.get("README.md", []), 1):
        if README_STATUS.match(line):
            report("readme", root / "README.md", n, "status line in the README: progress goes in the roadmap")
            break
