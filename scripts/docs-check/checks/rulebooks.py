# SPDX-License-Identifier: MPL-2.0
"""Rulebooks, their index, the instruction files' caps, and the length of every other doc.

rule         a rulebook's `### ` headings and Check lines have the shape the Gallery app's Rules tab
             reads (forge-ios `RulesDocument(markdown:)`); a rulebook split into `<name>-<part>.md`
             files beside `<name>.md` is numbered as one
rules-index  the index file's first table lists every rulebook in docs/conventions/, one per row
cap          AGENTS.md, CLAUDE.md, the index and each rulebook stay under their caps
front-door   CLAUDE.md starts with @AGENTS.md
claude-md    CLAUDE.md is the one line @AGENTS.md, beside AGENTS.md (h3ckman/forge#386)
length       every other doc under docs/ warns past caps["doc"]
"""
from __future__ import annotations

import fnmatch
import os
import re
from pathlib import Path

from . import core
from .common import Report, prose_lines
from .config import Context, matches

RULE = re.compile(r"^### (\d+)\. (\S.*)$")
CHECK = "**Check:**"
GENERATED = re.compile(r"\bgenerated\b", re.IGNORECASE)
GENERATED_KEY = re.compile(r"^generated\s*:")
SEPARATOR = re.compile(r"^\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$")
CONVENTIONS = "docs/conventions/"


def run(ctx: Context, report: Report) -> None:
    books = rulebooks(ctx)
    families: dict[str, list[str]] = {}
    for rel in books:
        if not ctx.layout.is_exempt("rule", rel):
            families.setdefault(family(rel, books), []).append(rel)
    for base, members in families.items():
        seen: dict[int, tuple[str, int]] = {}
        for rel in sorted(members, key=lambda r: (r != base, r)):
            check_rules(ctx.root / rel, ctx.lines(rel), report, seen, rel)
        for number in range(1, max(seen, default=0) + 1):
            if number not in seen:
                report("rule", ctx.root / base, 1, f"rule {number} is missing: a retired rule keeps its heading")
    check_index(ctx, report)
    check_caps(ctx, books, report)
    check_front_door(ctx, report)
    check_claude_md(ctx, report)
    check_length(ctx, books, report)


def rulebooks(ctx: Context) -> list[str]:
    return [f for f in ctx.files if f.endswith(".md") and Path(f).name != "README.md"
            and matches(f, ctx.layout.rulebooks)]


def family(rel: str, books: list[str]) -> str:
    """The rulebook a file's rules are numbered in: `ui-layout.md` beside `ui.md` is part of `ui.md`."""
    folder, name = os.path.split(rel)
    head = name[:-len(".md")].split("-", 1)[0]
    base = Path(folder, head + ".md").as_posix()
    return base if base != rel and base in books else rel


def frontmatter_end(lines: list[str]) -> int:
    """How many lines a leading `---` block takes, closing line included (0 when there's none)."""
    if lines and lines[0] == "---":
        for i, line in enumerate(lines[1:], 1):
            if line == "---":
                return i + 1
    return 0


def check_rules(path: Path, lines: list[str], report: Report,
                seen: dict[int, tuple[str, int]], rel: str) -> None:
    """One file's rules; `seen` holds the numbers its rulebook has used so far, with file and line."""
    # The app's parser doesn't skip code fences, so neither does this.
    start = frontmatter_end(lines)
    topic = False
    rule: tuple[int, list[tuple[int, str]]] | None = None  # heading line, the rule's lines

    def finish() -> None:
        if rule is None:
            return
        heading, body = rule
        filled = [(n, line) for n, line in body if line.strip()]
        checks = [n for n, line in body if line.startswith(CHECK)]
        last = filled[-1] if filled else None
        if not last or not last[1].startswith(CHECK) or not last[1][len(CHECK):].strip():
            report("rule", path, heading, "rule doesn't end with a **Check:** line: make its last line **Check:** and what to check")
        elif len(checks) > 1:
            report("rule", path, heading, "rule has more than one **Check:** line: keep only the last")

    title = None
    for n, line in enumerate(lines[start:], start + 1):
        if line.startswith("# "):
            # The parser reads every `# ` line as the page title, and the rule around it carries on.
            if title is None:
                title = n
            else:
                report("rule", path, n, f"a second '# ' line retitles the page (the title is on line {title}): "
                       "use a deeper heading, or start code comments with something else")
        if line.startswith(("## ", "### ")):
            finish()
            rule = None
        if line.startswith("## "):
            topic = True
        elif line.startswith("### "):
            m = RULE.match(line)
            if not m:
                report("rule", path, n, "heading isn't a rule: rulebook ### headings are '### N. Title'; use ## or bold for others")
                continue
            number = int(m.group(1))
            if number in seen:
                where, first = seen[number]
                place = f"line {first}" if where == rel else f"{where}, line {first}"
                report("rule", path, n, f"rule {number} is numbered again (first on {place}): renumber one")
            else:
                seen[number] = (rel, n)
            if not topic:
                report("rule", path, n, "rule comes before any ## topic: put it under one")
            rule = (n, [])
        elif rule is not None:
            rule[1].append((n, line))
    finish()


def table_rows(lines: list[str]) -> list[tuple[int, str]]:
    """The data rows of the first Markdown table outside code, with their line numbers."""
    rows: list[tuple[int, str]] = []
    for n, line in prose_lines(lines):
        if line.lstrip().startswith("|"):
            rows.append((n, line))
        elif rows:
            break
    return [(n, line) for n, line in rows[1:] if not SEPARATOR.match(line.strip())]


def check_index(ctx: Context, report: Report) -> None:
    index = ctx.layout.index
    if not (ctx.root / index).is_file() or ctx.layout.is_exempt("rules-index", index):
        return
    path = ctx.root / index
    folder = os.path.dirname(index)
    listed: set[str] = set()
    for n, row in table_rows(ctx.lines(index)):
        books = set()
        for _, target in core.link_targets([row]):
            file_part = target.split("#", 1)[0].split("?", 1)[0]
            if not file_part:
                continue
            rel = os.path.normpath(file_part.lstrip("/") if file_part.startswith("/") else os.path.join(folder, file_part))
            rel = Path(rel).as_posix()
            if rel.startswith(CONVENTIONS) and rel.count("/") == 2 and rel.endswith(".md") and not rel.endswith("/README.md"):
                books.add(rel)
        if not books:
            report("rules-index", path, n, "row lists something that isn't a rulebook: link one docs/conventions/*.md per row")
        elif len(books) > 1:
            report("rules-index", path, n, f"row links {len(books)} rulebooks: give each its own row")
        listed |= books
    for rel in ctx.files:
        if (rel.startswith(CONVENTIONS) and rel.count("/") == 2 and rel.endswith(".md")
                and not rel.endswith("/README.md") and rel not in listed):
            report("rules-index", path, 1, f"{rel} isn't listed: add a row for it to the index's table")


def check_caps(ctx: Context, books: list[str], report: Report) -> None:
    caps = ctx.layout.caps
    limits = [("AGENTS.md", caps["agents"], "the agents' front door"),
              ("CLAUDE.md", caps["claude"], "Claude's front door, which points at AGENTS.md"),
              (ctx.layout.index, caps["conventions"], "the rulebook index")]
    limits += [(rel, caps["rulebook"], "a rulebook") for rel in books if rel.startswith(CONVENTIONS)]
    for rel, cap, what in limits:
        if ctx.layout.is_exempt("cap", rel) or not (ctx.root / rel).is_file():
            continue
        count = len(ctx.lines(rel))
        if count > cap:
            report("cap", ctx.root / rel, 1, f"{count} lines, over the cap of {cap} for {what}: move detail into docs/ and link it")


def check_front_door(ctx: Context, report: Report) -> None:
    rel = "CLAUDE.md"
    if not (ctx.root / rel).is_file() or ctx.layout.is_exempt("front-door", rel):
        return
    for n, line in enumerate(ctx.lines(rel), 1):
        if not line.strip() or line.startswith("#"):
            continue
        if line.strip() != "@AGENTS.md":
            report("front-door", ctx.root / rel, n, "CLAUDE.md should start with @AGENTS.md on a line of its own (forge DOC-14: it is only that line)")
        return
    report("front-door", ctx.root / rel, 1, "CLAUDE.md should start with @AGENTS.md on a line of its own (forge DOC-14: it is only that line)")


def check_claude_md(ctx: Context, report: Report) -> None:
    """CLAUDE.md is the one line @AGENTS.md: instructions change only in AGENTS.md (forge DOC-14)."""
    claude, agents = "CLAUDE.md", "AGENTS.md"
    if not (ctx.root / claude).is_file():
        if (ctx.root / agents).is_file() and not ctx.layout.is_exempt("claude-md", agents):
            report("claude-md", ctx.root / agents, 1, "no CLAUDE.md beside AGENTS.md: add it as the one line @AGENTS.md, "
                   "so Claude Code loads AGENTS.md in every version and session")
        return
    if ctx.layout.is_exempt("claude-md", claude):
        return
    for n, line in enumerate(ctx.lines(claude), 1):
        if line.strip() and line.strip() != "@AGENTS.md":
            report("claude-md", ctx.root / claude, n, "CLAUDE.md should be only the line @AGENTS.md: "
                   "move this into AGENTS.md, where instructions change")
            return


def generated(lines: list[str]) -> bool:
    """The first line says it's generated, or a leading frontmatter block has a `generated:` key."""
    if lines and GENERATED.search(lines[0]):
        return True
    end = frontmatter_end(lines)
    return any(GENERATED_KEY.match(line) for line in lines[1:end - 1])


def check_length(ctx: Context, books: list[str], report: Report) -> None:
    cap = ctx.layout.caps["doc"]
    skip = {rel for rel in books if rel.startswith(CONVENTIONS)}
    for rel in sorted(ctx.texts):
        if not rel.startswith("docs/") or rel in skip:
            continue
        if any(fnmatch.fnmatch(rel, g) for g in ctx.exempt_length) or ctx.layout.is_exempt("length", rel):
            continue
        lines = ctx.lines(rel)
        if len(lines) > cap and not generated(lines):
            report("length", ctx.root / rel, 1, f"{len(lines)} lines, over {cap} (the rule's limit is about 1000): split it or move history out")
