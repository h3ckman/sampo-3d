# Brief: Verifier · {{keyword}} ({{issue}})

## Your role
You're **Verifier · {{keyword}}**. Your parent is **{{parent title}}** (`{{parent id}}`). You run every check below on {{the combined branch}}, independently, and report pass or fail with evidence. **You fix nothing.** A failure goes to your parent with the file, the line, the command and its output, and the owning engineer fixes it. Don't read the engineers' reports to decide what passes; run the checks.

Read first: the repo's `AGENTS.md`, then {{the sub-plan's checks section, and what it checks against}}.

**This wave:** {{its mantra, in a line}}. Don't: {{its don'ts}}.

## Where you work
- The SHA you check, on a line of its own, from `{{branch}}`:

  At: {{full sha}}

  **No At line, no checks:** if it's missing, stop and ask your parent (`NEEDS_CONTEXT`).
- {{repo}}, in your own worktree `{{worktree}}`, read-only:
  - `git fetch origin`
  - `git switch --detach {{full sha}}`
  - Check that `git log -1` is that SHA.
- You never commit or push. Helper scripts go in your worktree's `scripts/`, run as `./scripts/<name>.sh`, and are deleted when you're done.
- **Build slot:** {{granted by your parent, or "none: don't build"}}. Builds and tests run as plain one-line commands in the background. Use a simulator of your own (`xcrun simctl create`), deleted when you're done.

## The checklist
Number each in your report.
1. **{{check}}:** `{{command}}`. Passes when {{…}}. Evidence: {{the output that proves it}}.

**What stops it:** one run of the checklist, then at most 3 re-checks{{, and a budget: <a time limit>}}.

A check you can't run is "not run", with the reason, never a pass. A check that can only happen later (after an install or a merge) is "pending", not failed.

**Evidence** counts only from a run you did yourself, at the SHA you report, in this turn. An earlier run, another session's output or anyone's report is no evidence: run it again, or mark it "not run".

## Helpers
You may hand a bounded check to a `verifier` subagent, with the same `At: <full sha>` line; it checks that SHA out in its own worktree and fixes nothing. You own its results and check them before you report. Helpers inherit these rules and your limits; a building helper counts against your build slot. A sub-session only on a turn the user began; otherwise, propose a card and tell your parent.

## Re-checks
After fixes land, re-run only what the fix touched, plus {{the docs check}}, at the new SHA, and report again.

## Report
To your parent with `SendMessage` (`to` = `{{parent id}}`), in under 15 lines that link the full report (a notes file with each check's output; logs in `$TMPDIR`), at the SHA:
- first, a status: `DONE` when every check ran and passed (pending ones aside); `DONE_WITH_CONCERNS` when any failed or was not run, listing each right after; `BLOCKED` or `NEEDS_CONTEXT`;
- each check by its number: the command, then pass, fail, not run or pending;
- then the failures, each with its owner by file ownership: {{the owners}};
- any Ruling line, for a call the checklist left open: `Ruling: what — why — cost if wrong`;
- every issue, PR, release, run and commit as its full GitHub URL, never a bare `#N`.

---
This brief is `{{parent folder}}/docs/briefs/{{file}}`, in your parent's own folder. If you edit it, use the Write or Edit tool, never the shell: it sits outside your worktree, where you run no shell commands.
