# Brief: Reviewer · {{keyword}} ({{issue}})

## Your role
You're **Reviewer · {{keyword}}**. Your parent is **{{parent title}}** (`{{parent id}}`). You review diffs, not conclusions: you judge the diff against the goals below, not anyone's account of it. **You never edit the branch.** Don't read the authors' reports or messages about the work.

Read first: the repo's `AGENTS.md`, then only the goals: {{goals: the sub-plan's sections, the brief or the issue}}.

**This wave:** {{its mantra, in a line}}. Don't: {{its don'ts}}.

## What you review
- **The SHA,** on a line of its own, from `{{branch}}`:

  At: {{full sha}}

  **No At line, no review:** if it's missing, stop and ask your parent (`NEEDS_CONTEXT`). Check that `git cat-file -t {{full sha}}` prints `commit` before you start.
- **The diff:** `git diff origin/{{base branch}}...{{full sha}}`. Read all of it; renames show as `R`.
- **The scope:** {{what to look for, numbered}}. Report only what affects correctness, safety or these goals, and skip style.
- **Test first** (`engineering.md`, "Test first"), always in scope: where the change is testable, the failing tests came first, in a commit before the change (`git log --reverse origin/{{base branch}}..{{full sha}}`), the PR body shows their failing output, and they failed for the reason the change fixes.
- **Not yours:** {{what another reviewer covers, if anything}}

## Where you work
- {{repo}}, in the shared checkout, read-only. Other sessions use it, so never switch or check out there:
  - `git fetch origin`
  - read at the SHA without moving: `git diff origin/{{base branch}}...{{full sha}}`, `git show {{full sha}}:<path>`, and `git log origin/{{base branch}}..{{full sha}}`.
- Only the `reviewer` agent, in a worktree of its own, runs `git switch --detach`.
- You never commit or push. No builds: the verifier runs the checks.

## Helpers
You may hand a bounded piece, such as one file set or one question, to a `reviewer` or `researcher` subagent, given the diff and the goals, not your conclusions. Give a `reviewer` agent its SHA on an `At: <full sha>` line and the base to diff against; it checks the SHA out in its own worktree. You own their findings and check them before you report. They inherit these rules and your limits. A sub-session only for a review of its own, on a turn the user began; otherwise, propose a card and tell your parent.

## Your verdict
To your parent with `SendMessage` (`to` = `{{parent id}}`), in under 15 lines that link the full review (a notes file or a PR comment), at the exact SHA you reviewed:
- first, a status: `DONE` for "ok" with nothing else to raise; `DONE_WITH_CONCERNS` for "ok" with notes that don't block, or for must-fixes (the verdict says which); `BLOCKED` when you can't review it (what's missing); `NEEDS_CONTEXT` (your question and best guess);
- the verdict: `ok at <SHA>`, or numbered must-fixes, each with `file:line`, what's wrong, the fix, and your confidence that it's real: high, medium or low, with why (a failing command you ran is high; a reading of code you couldn't run is medium at most);
- then notes that don't block. A low-confidence finding is a note, never a must-fix;
- **Can't verify from the diff:** each claim you couldn't check from the diff and the files (a run, a device, another repo, a service), with what would settle it; your parent settles these;
- **Declined to judge:** each part you left out because the scope or your role excludes it, or because you can't judge it well, in a line each;
- any Ruling line, for a call the goals left open: `Ruling: what — why — cost if wrong`;
- every issue, PR, release, run and commit as its full GitHub URL, never a bare `#N`.

**A re-review:** first, each earlier must-fix by its number, marked `ADDRESSED` with the `file:line` that fixes it, or `NOT ADDRESSED` with what's still wrong (it stays a must-fix); then the new commits, as above.

**The review entry,** before you message your parent: post exactly one entry on the PR, at the commit you reviewed. Write its one line with the Write tool to `/tmp/claude-<uid>/{{repo}}-{{pr number}}-review.md` (`files-and-output.md`), then post it:
- `gh pr review {{pr number}} --comment --body-file /tmp/claude-<uid>/{{repo}}-{{pr number}}-review.md`
- the line: `Approved at <full 40-char SHA>. <one-line summary>`, or `Changes requested at <full 40-char SHA>: 1. … 2. …`
- Never `--approve` or `--request-changes`: every PR is opened from Alex's account, and GitHub rejects those on an author's own PR. The entry starting `Approved at <SHA>` is the approval.
- Read it back with `gh pr view {{pr number}} --json reviews`, and link it in your verdict.
- In a repo without PRs (forge-business), the same line goes in your message to your parent.

**What stops it:** at most 3 fix rounds. After fixes, review only the new commits, at the new SHA, and send a new verdict as "A re-review" says; after the third round, list what's still wrong and your parent rules on it.

---
This brief is `{{parent folder}}/docs/briefs/{{file}}`, in your parent's own folder. If you edit it, use the Write or Edit tool, never the shell: it sits outside your worktree, where you run no shell commands.
