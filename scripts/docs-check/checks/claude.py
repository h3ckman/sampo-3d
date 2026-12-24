# SPDX-License-Identifier: MPL-2.0
"""What Claude Code can't load as written, in every repo (Claude Code's memory docs,
https://code.claude.com/docs/en/memory): paths with spaces (path-space), @ imports split by a space
(import-space) or wrapped in quotes (import-quoted), and instruction files too long to load whole
(rule-size).

Instruction files are CLAUDE.md and AGENTS.md at any depth, .claude/rules/**/*.md, .agents/rules/**/*.md
(the kit's rules, which .claude/rules/ links to: h3ckman/forge#386), and the files they import, followed
up to four hops as Claude Code does; a file reached by two paths is read once. Also (rule-home): a file
in .claude/rules/ that isn't a link, and isn't a kit copy .claude/kit.json pins. Reads git's own list of files, so hidden
folders, third_party/ and build/ are seen too."""
from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path

from .common import Report, git, strip_code

DOCS = "Claude Code's memory docs, code.claude.com/docs/en/memory"
MAX_HOPS = 4
MAX_CHARS = 40_000
INSTRUCTIONS = {"CLAUDE.md", "AGENTS.md"}
RULES = ".claude/rules/"
AGENT_RULES = ".agents/rules/"
PIN = ".claude/kit.json"
# `@` at the start of a line or after whitespace, then a path; `\ ` escapes a space in it.
IMPORT = re.compile(r"(?:^|(?<=\s))@((?:\\ |[^\s])+)")
# "@path", '@path', @"path", @'path'.
QUOTED = re.compile(r"""(?:^|(?<=\s))(?:(["'])@[^\s"']+\1|@(["'])[^"']+\2)""")
COMMENT_OPEN, COMMENT_CLOSE = "<!--", "-->"
TRAILING = ".,;:)"


def run(root: Path, report: Report) -> None:
    try:
        files = [p for p in git(root, "ls-files", "-z").split("\0") if p]
    except (OSError, subprocess.CalledProcessError):
        return
    check_spaces(root, files, report)
    check_rule_home(root, files, report)
    for path, text in instruction_files(root, files):
        check_imports(root, path, text.splitlines(), report)
        if len(text) > MAX_CHARS:
            report("rule-size", path, 1, f"{len(text)} characters, over {MAX_CHARS:,}: Claude Code may not "
                   f"load all of it; split it or move detail into a linked doc ({DOCS})")


def check_spaces(root: Path, files: list[str], report: Report) -> None:
    """One warning per topmost file or folder whose name has a space."""
    seen: set[str] = set()
    for rel in files:
        parts = rel.split("/")
        for i, part in enumerate(parts):
            if " " in part:
                top = "/".join(parts[:i + 1])
                if top not in seen:
                    seen.add(top)
                    report("path-space", root / top, 1, f"'{top}' has a space: @ imports and path rules "
                           f"can't name it without escaping; rename it ({DOCS})")
                break


def check_rule_home(root: Path, files: list[str], report: Report) -> None:
    """A rule's home is .agents/rules/ or docs/conventions/, and .claude/rules/ links to it. A plain
    file there that the pin lists is the kit check's (kit.json), not this one's."""
    try:
        pinned = set(json.loads((root / PIN).read_text(encoding="utf-8")).get("files", {}))
    except (OSError, ValueError, AttributeError):
        pinned = set()
    for rel in files:
        path = root / rel
        if rel.startswith(RULES) and rel.endswith(".md") and not path.is_symlink() and rel not in pinned:
            report("rule-home", path, 1, f"'{rel}' is a plain file: a rule's home is {AGENT_RULES} (the kit's) or "
                   f"docs/conventions/ (a rulebook), with {RULES} linking to it (forge DOC-14)")


def instruction_files(root: Path, files: list[str]) -> list[tuple[Path, str]]:
    """The instruction files and everything they import within the repo, up to MAX_HOPS hops."""
    start: list[Path] = []
    for rel in files:
        path = root / rel
        if Path(rel).name in INSTRUCTIONS:
            start.append(path)
        elif rel.startswith(AGENT_RULES) and rel.endswith(".md"):
            start.append(path)
        elif rel.startswith(RULES) or rel == RULES.rstrip("/"):
            resolved = path.resolve()
            if resolved.is_dir():
                # A linked folder of rules: shown under its link, so findings keep repo paths.
                start.extend(path / f.relative_to(resolved) for f in sorted(resolved.rglob("*.md")))
            elif resolved.suffix == ".md":
                start.append(path)
    found: dict[Path, str] = {}
    frontier = [p for p in start if p.is_file()]
    for _ in range(MAX_HOPS + 1):
        following = []
        for path in frontier:
            key = path.resolve()
            if key in {p.resolve() for p in found}:
                continue
            try:
                text = path.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            found[path] = text
            for _n, target, _token, _rest in imports(text.splitlines()):
                resolved = existing(root, path, target)
                if resolved is not None and resolved.is_file():
                    following.append(resolved)
        frontier = following
    return sorted(found.items())


def visible(lines: list[str]) -> list[tuple[int, str]]:
    """Lines as Claude Code reads them for imports: no fenced blocks, code spans or HTML comments."""
    result, in_comment = [], False
    for n, line in strip_code(lines):
        kept = ""
        while line:
            if in_comment:
                end = line.find(COMMENT_CLOSE)
                if end < 0:
                    line = ""
                else:
                    line, in_comment = line[end + len(COMMENT_CLOSE):], False
            else:
                start = line.find(COMMENT_OPEN)
                if start < 0:
                    kept, line = kept + line, ""
                else:
                    kept, line, in_comment = kept + line[:start], line[start + len(COMMENT_OPEN):], True
        result.append((n, kept))
    return result


def imports(lines: list[str]) -> list[tuple[int, str, str, str]]:
    """Each @ import: its line, its path (escapes undone), the token as written and the text after it."""
    found = []
    for n, line in visible(lines):
        quoted = [m.span() for m in QUOTED.finditer(line)]
        for m in IMPORT.finditer(line):
            if any(a <= m.start() < b for a, b in quoted):
                continue
            token = m.group(1)
            found.append((n, token.replace("\\ ", " "), token, line[m.end():]))
    return found


def resolve_import(root: Path, source: Path, target: str) -> Path | None:
    """The file an import names, or None when it's home-relative, absolute or leaves the repo."""
    if target.startswith(("~", "/")):
        return None
    path = (source.parent / target).resolve()
    try:
        path.relative_to(root.resolve())
    except ValueError:
        return None
    return path


def existing(root: Path, source: Path, target: str) -> Path | None:
    """The path an import names, as written or without a sentence's closing punctuation, if it exists."""
    for candidate in (target, target.rstrip(TRAILING)):
        path = resolve_import(root, source, candidate)
        if path is not None and path.exists():
            return path
    return None


def check_imports(root: Path, path: Path, lines: list[str], report: Report) -> None:
    for n, line in visible(lines):
        for m in QUOTED.finditer(line):
            report("import-quoted", path, n, f"{m.group(0)} is quoted, so Claude Code doesn't import it: drop "
                   f"the quotes to import it, or use backticks for a mention ({DOCS})")
    for n, target, token, rest in imports(lines):
        if not rest.startswith(" ") or target.startswith(("~", "/")) or existing(root, path, target) is not None:
            continue
        following = rest.split()
        if not following:
            continue
        word = following[0]
        joined = f"{target} {word}"
        if existing(root, path, joined) is not None or "/" in word or word.rstrip(TRAILING).endswith(".md"):
            report("import-space", path, n, f"@{token} {word} looks like a path with a space, which Claude Code "
                   f"reads as @{token}: escape it (@{token}\\ {word}) or rename the path ({DOCS})")
