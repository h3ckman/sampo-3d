# SPDX-License-Identifier: MPL-2.0
"""Paths the repo names: `docs/…` paths exist (docpath); links into a sibling repo resolve when it's
cloned beside this one (sibling)."""
from __future__ import annotations

import os
import re
import subprocess
from pathlib import Path

from .common import INLINE_CODE, Report, git, prose_lines
from .config import Context
from .core import FROZEN, link_targets
from .rulebooks import generated

SIBLINGS = ("forge-business", "forge-android", "forge-ios", "forge", "SlicerKit", "sampo-3d", "ViewportKit",
            "OrcaCore", "OrcaSlicer")
# One repo under two names: sampo-3d's folder is still ViewportKit until it's moved (forge#269).
SAME_REPO = ({"sampo-3d", "viewportkit"},)
DOC_PATH = re.compile(r"(?<![\w./-])docs/[^\s`'\"()]*")
SIBLING_PATH = re.compile(r"(?<![\w./-])\.\./[\w.-]+/[^\s`'\"()]*")
PLACEHOLDER = re.compile(r"[<>*{}…$?\[]|YYYY")
TRAILING = ".,:;)]'\""
LINE_SUFFIX = re.compile(r":L?\d+(?:-L?\d+)?$")
# A branch named for its type (`docs/agent-docs`), not a path: one segment, no extension, no slash.
BRANCH = re.compile(r"^docs/[\w-]+$")
# What doesn't say which repo a path is in: web addresses, link targets, issue references (forge-ios#12).
NOT_A_REPO = re.compile(r"https?://\S+|\]\([^)]*\)|[\w-]+#\d+")
CLAUSE_END = re.compile(r"[.!?]\s|\|")
NEW_ITEM = re.compile(r"^\s*(?:[-*+]|\d+\.|#+)\s")
# Code and config files, by the comment markers they use; the path is checked only in comments.
HASH = {".py", ".sh", ".bash", ".zsh", ".toml"}
SLASH = {".swift", ".rs", ".kt", ".kts", ".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".xcconfig"}
# Files whose `docs/…` paths are real references wherever they sit: workflow path filters, bundled files.
WHOLE = {".yml", ".yaml", ".pbxproj"}
FIXTURES = "tools/docs/tests/"
# Docs whose `docs/…` paths may name what's gone or still to come: frozen records, and plans.
UNCHECKED = FROZEN + ("docs/plans/",)


def run(ctx: Context, report: Report) -> None:
    others = sibling_names(ctx)
    home = None
    for rel, lines in sorted(ctx.texts.items()):
        if rel.startswith(FIXTURES):
            continue
        if not rel.startswith(UNCHECKED) and not ctx.layout.is_exempt("docpath", rel):
            for n, prefix, token in code_spans(lines, DOC_PATH):
                check_doc_path(ctx, report, rel, n, prefix, token, others)
        if not ctx.layout.is_exempt("sibling", rel):
            home = home or ctx.siblings_home()
            check_sibling_links(ctx, report, rel, lines, home)
            if not rel.startswith(FROZEN):
                for n, _, token in code_spans(lines, SIBLING_PATH):
                    check_sibling_path(ctx, report, rel, n, token, home)

    for rel in ctx.files:
        ext = Path(rel).suffix
        if rel.startswith(FIXTURES) or ext not in HASH | SLASH | WHOLE or ctx.layout.is_exempt("docpath", rel):
            continue
        lines = ctx.lines(rel)
        if generated([line for line in lines[:3] if "SPDX-License-Identifier" not in line]):
            continue  # its comments come from elsewhere: fix the path at the source
        chunks = list(enumerate(lines, 1)) if ext in WHOLE else comments(lines, "#" if ext in HASH else "//", ext == ".py")
        previous = {n: text for n, text in chunks}
        for n, text in chunks:
            for m in DOC_PATH.finditer(text):
                prefix = previous.get(n - 1, "") + " " + text[:m.start()]
                check_doc_path(ctx, report, rel, n, prefix, m.group(0), others)


def sibling_names(ctx: Context) -> re.Pattern:
    """A sibling repo's name as a word, leaving out this repo's own."""
    try:
        own = Path(git(ctx.root, "rev-parse", "--path-format=absolute", "--git-common-dir").strip()).parent.name
    except (OSError, subprocess.CalledProcessError):
        own = ctx.root.name
    mine = next((g for g in SAME_REPO if own.lower() in g), {own.lower()})
    names = [re.escape(s) for s in SIBLINGS if s.lower() not in mine]
    return re.compile(r"(?<![\w-])(?:" + "|".join(names) + r")(?![\w-])")


def code_spans(lines: list[str], pattern: re.Pattern) -> list[tuple[int, str, str]]:
    """Matches of `pattern` inside inline code in a doc's prose, with the text before each: its line so
    far, after the line before when this one continues it."""
    found, last = [], (0, "")
    for n, line in prose_lines(lines):
        before = last[1] if last[0] == n - 1 and last[1].strip() and not NEW_ITEM.match(line) else ""
        for span in INLINE_CODE.finditer(line):
            ticks = len(span.group(1))
            content = span.group(0)[ticks:-ticks]
            for m in pattern.finditer(content):
                found.append((n, before + " " + line[:span.start()] + content[:m.start()], m.group(0)))
        last = (n, line)
    return found


def comments(lines: list[str], marker: str, python: bool) -> list[tuple[int, str]]:
    """The comment text on each line: after `marker` outside a string, inside /* … */, or on a line
    starting with *. Python's triple-quoted strings are skipped."""
    found, block, quoted = [], False, False
    for n, line in enumerate(lines, 1):
        if python and (line.count('"""') + line.count("'''")) % 2:
            quoted = not quoted
            continue
        if quoted:
            continue
        if block:
            found.append((n, line))
            block = "*/" not in line
            continue
        start = comment_start(line, marker)
        if start is not None:
            text = line[start:]
            found.append((n, text))
            block = text.startswith("/*") and "*/" not in text
        elif marker == "//" and line.strip().startswith("*"):
            found.append((n, line))
    return found


def comment_start(line: str, marker: str) -> int | None:
    """Where a comment starts on the line (`marker`, or /* for //-languages), outside quotes."""
    quote, i = None, 0
    while i < len(line):
        c = line[i]
        if quote:
            if c == "\\":
                i += 1
            elif c == quote:
                quote = None
        elif c in "\"'":
            quote = c
        elif line.startswith(marker, i) or (marker == "//" and line.startswith("/*", i)):
            return i
        i += 1
    return None


def clean(token: str) -> str | None:
    """The path a token names, or None for placeholders and globs."""
    if PLACEHOLDER.search(token):
        return None
    token = token.split("#", 1)[0].rstrip(TRAILING)
    return LINE_SUFFIX.sub("", token).rstrip(TRAILING)


def in_other_repo(prefix: str, others: re.Pattern) -> bool:
    """The clause before the path names a sibling repo: "forge's `docs/x`", "in the `forge` repo: `docs/x`",
    "SlicerKit's `docs/a.md` and `docs/b.md`"."""
    clause = CLAUSE_END.split(NOT_A_REPO.sub(" ", prefix))[-1]
    return bool(others.search(clause))


def check_doc_path(ctx: Context, report: Report, rel: str, n: int, prefix: str, token: str,
                   others: re.Pattern) -> None:
    path = clean(token)
    if not path or BRANCH.match(path) or in_other_repo(prefix, others):
        return
    if not (ctx.root / path).exists():
        report("docpath", ctx.root / rel, n, f"names {path}, which doesn't exist: fix the path or drop it")


def check_sibling_links(ctx: Context, report: Report, rel: str, lines: list[str], home: Path) -> None:
    folder = (ctx.root / rel).parent
    for n, target in link_targets(lines):
        file_part = target.split("#", 1)[0].split("?", 1)[0]
        if not file_part or file_part.startswith("/"):
            continue
        parts = Path(os.path.relpath(os.path.normpath(folder / file_part), ctx.root)).parts
        if len(parts) >= 3 and parts[0] == ".." and parts[1] != "..":
            check_in_sibling(ctx, report, rel, n, target, home, parts[1], parts[2:])


def check_sibling_path(ctx: Context, report: Report, rel: str, n: int, token: str, home: Path) -> None:
    path = clean(token)
    if not path:
        return
    parts = Path(os.path.normpath(path)).parts
    if len(parts) >= 3 and parts[0] == ".." and parts[1] != "..":
        check_in_sibling(ctx, report, rel, n, path, home, parts[1], parts[2:])


def check_in_sibling(ctx: Context, report: Report, rel: str, n: int, shown: str, home: Path,
                     name: str, rest: tuple[str, ...]) -> None:
    sibling = home / name
    if sibling.is_dir() and not sibling.joinpath(*rest).exists():
        report("sibling", ctx.root / rel, n, f"{shown} isn't in {name} (checked in {sibling})")
