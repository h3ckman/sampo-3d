#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check a repo's docs against the Forge layout (D-46, forge docs/conventions/docs.md, docs/plans/done/docs-check.md).

  check.py [REPO_ROOT] [--staged | --since REF] [--strict] [--max-lines 700] [--exempt GLOB ...]

Fail (exit 1):
  link        a relative Markdown link points at a file that isn't there
  conflict    a doc still has merge markers (<<<<<<< or >>>>>>>)
Warn (exit 0 unless --strict; a repo makes one fail by naming it in docs/layout.toml's `fail`):
  anchor      a link to a section (`file.md#part`, `#part`) of a Markdown file in the repo names a heading
              or HTML id that file doesn't have (GitHub's anchors: lowercase, punctuation dropped, spaces
              as hyphens, a repeated heading's -1, -2)
  length      a doc under docs/ is over --max-lines, 700 by default (the rule's limit is about 1000 lines;
              LICENSE, templates and generated docs exempt)
  status      a plan or decision has no status line
  plan-done   a plan's status says it's finished, but it isn't in docs/plans/done/
  outcome     a plan in docs/plans/done/ has no outcome line
  index       a decision or plan is missing from its README, or the README's status differs from the file's
  drift       a doc calls a decision "proposed" after the decision itself says otherwise
  readme      the README has a status line (a README says what the thing is and how to use it; progress
              goes in the roadmap, issues and release notes)
  path-space  a tracked file or folder has a space in its name
  import-space  an @ import in an instruction file reads as a path with a space Claude Code won't resolve
  import-quoted an @ import is in quotes ("@path", @"path"), which Claude Code doesn't import
  rule-size   an instruction file (CLAUDE.md, AGENTS.md, .claude/rules/, .agents/rules/, and what they
              import) is over 40,000 characters
  rule-home   a file in .claude/rules/ isn't a link and isn't a kit copy .claude/kit.json pins: a rule's
              home is .agents/rules/ or docs/conventions/, linked from .claude/rules/
With --staged (the pre-commit hook) or --since REF (a pull request), also:
  related     a doc in docs/ or the README mentions a changed file (its path, folder, package or file name) but wasn't changed

In a repo with docs/layout.toml (its format: checks/config.py), also these, each a warning unless the
file's `fail` list names it (the file's own mistakes, [layout], always fail; on Python before 3.11 the
layout checks are skipped with one [layout-skipped] warning, which --strict leaves a warning):
  loose       a doc sits directly in docs/ but isn't listed (README.md and roadmap.md by default)
  folder      a folder in docs/ isn't listed
  area        an area folder holds fewer than three docs
  depth       a written doc sits more than two folders below docs/ (asset trees exempt)
  name        a name under docs/ isn't lowercase kebab-case (README, AGENTS, CLAUDE, CONVENTIONS, CONTRIBUTING,
              LICENSE, NOTICE excepted)
  dated       a report isn't YYYY-MM-DD-topic.md with a real date not in the future, or an image folder
              doesn't share its report's name
  stutter     a name repeats its folder's
  docpath     a docs/… path in backticks, a code comment, a workflow or the Xcode project doesn't exist
              (plans, frozen docs and generated files, marked on their first line after SPDX, skipped)
  sibling     a link into a sibling repo doesn't resolve, when that repo is cloned beside this one
  rule        a rulebook's rule isn't `### N. Title`, unique (across `<name>-*.md` parts), under a `## ` topic, ending with **Check:**
  rules-index CONVENTIONS.md doesn't list every rulebook in docs/conventions/, or lists something else
  cap         AGENTS.md, CLAUDE.md, CONVENTIONS.md or a rulebook is over its cap (80, 30, 150, 400 lines)
  front-door  CLAUDE.md doesn't start with @AGENTS.md
  claude-md   CLAUDE.md holds more than the one line @AGENTS.md, or AGENTS.md has no CLAUDE.md beside it
  length      as above, but only a first-line marker or a `generated` frontmatter key makes a doc generated
  frozen      with --staged or --since, a report or finished plan changed beyond its link targets

Reads the files git tracks (so build output and ignored files are skipped). Links that leave the repo
(side-by-side repos) and web links are not checked (the weekly run checks web links with lychee), nor `images/…` links listed in an `images.json` beside
the doc (images a build pulls from another repo, as in docs/pitch). Inside GitHub Actions the findings are also printed
as annotations. Python 3 standard library only.
"""
from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from checks import claude, core, frozen, layout, naming, paths, rulebooks  # noqa: E402
from checks.common import changed_files, markdown_files  # noqa: E402
from checks.config import Context, all_files, load_layout  # noqa: E402

LAYOUT_CHECKS = (layout, naming, paths, rulebooks, frozen)
# Warnings that stay warnings under --strict: they say a check didn't run, not that the docs are wrong.
ADVISORY = {"layout-skipped"}
Finding = tuple[str, str, int, str]


def parse(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("root", nargs="?", default=".", help="repo root (default: current directory)")
    parser.add_argument("--staged", action="store_true", help="also check against the staged changes (pre-commit)")
    parser.add_argument("--since", metavar="REF", help="also check against the changes since REF (a pull request's base)")
    parser.add_argument("--strict", action="store_true", help="exit 1 on warnings too")
    parser.add_argument("--max-lines", type=int, default=700)
    parser.add_argument("--exempt", action="append", default=[], metavar="GLOB",
                        help="docs exempt from the length check, relative to the root (repeatable)")
    args = parser.parse_args(argv)
    args.exempt = core.DEFAULT_EXEMPT + args.exempt
    return args


def collect(args: argparse.Namespace) -> tuple[list[Finding], set[str]]:
    """Every finding, and the kinds that fail rather than warn."""
    root = Path(args.root).resolve()
    findings: list[Finding] = []

    def report(kind: str, path: Path, line: int, message: str) -> None:
        findings.append((kind, path.relative_to(root).as_posix(), line, message))

    repo_layout = load_layout(root, report)
    texts: dict[str, list[str]] = {}
    anchor_cache: dict[Path, set[str]] = {}
    for path in markdown_files(root):
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        texts[path.relative_to(root).as_posix()] = lines
        core.check_file(root, path, lines, args, report, length=repo_layout is None, anchor_cache=anchor_cache)
    statuses = core.check_indexes(root, texts, report)
    core.check_drift(root, texts, statuses, report)
    core.check_readme(root, texts, report)
    claude.run(root, report)
    changed = changed_files(root, args.staged, args.since)
    if changed:
        core.check_changes(root, texts, changed, report)

    fail = {*core.FAIL, "layout"}
    if repo_layout is not None:
        fail |= set(repo_layout.fail)
        ctx = Context(root=root, layout=repo_layout, texts=texts, files=all_files(root), changed=changed,
                      staged=args.staged, since=args.since, exempt_length=args.exempt)
        for module in LAYOUT_CHECKS:
            module.run(ctx, report)
        findings = [(kind, rel, line, cite(root, kind, rel, message)) for kind, rel, line, message in findings]
    return findings, fail


# The shared doc rules each finding enforces, in forge docs/conventions/docs.md. Repos with a layout
# file get them in their messages; the others' output stays as it was.
RULES = {"length": "DOC-6", "loose": "DOC-12", "folder": "DOC-12", "area": "DOC-12", "depth": "DOC-12",
         "rule": "DOC-13", "cap": "DOC-14", "front-door": "DOC-14", "claude-md": "DOC-14", "rules-index": "DOC-15",
         "drift": "DOC-3", "related": "DOC-9"}


def cite(root: Path, kind: str, rel: str, message: str) -> str:
    """The message with its rule. Inside forge it's DOC-n; elsewhere forge DOC-n, since DOC-n there is the repo's own."""
    rule = RULES.get(kind)
    if kind in ("status", "plan-done", "outcome", "index"):
        rule = "DOC-4" if "/plans/" in rel else "DOC-3"
    elif kind == "frozen":
        rule = "DOC-4" if "/plans/" in rel else "DOC-5"
    if rule is None:
        return message
    in_forge = (root / "tools/docs/check.py").is_file()
    return f"{message} ({'' if in_forge else 'forge '}{rule})"


def main() -> int:
    args = parse()
    root = Path(args.root).resolve()
    findings, fail = collect(args)

    annotate = os.environ.get("GITHUB_ACTIONS") == "true"
    def fails(kind: str) -> bool:
        return kind in fail or (args.strict and kind not in ADVISORY)

    failed = any(fails(kind) for kind, *_ in findings)
    for kind, rel, line, message in findings:
        level = "error" if fails(kind) else "warning"
        print(f"{rel}:{line}: {level} [{kind}] {message}")
        if annotate:
            print(f"::{level} file={rel},line={line},title=docs {kind}::{message}")
    if findings:
        errors = sum(1 for kind, *_ in findings if fails(kind))
        print(f"docs check: {errors} error(s), {len(findings) - errors} warning(s) in {root.name}", file=sys.stderr)
    else:
        print(f"docs check: clean ({root.name})", file=sys.stderr)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
