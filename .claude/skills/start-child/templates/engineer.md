# Brief: Engineer · {{keyword}} ({{issue}})

## Your role
You're **Engineer · {{keyword}}**. Your parent is **{{parent title}}** (`{{parent id}}`). You build one deliverable, {{deliverable}}, in your own worktree, on files you alone own. You self-review, run your checks and report to your parent. You never touch another engineer's files: if you need a change there, send your parent the file, the line and the change.

Read first: the repo's `AGENTS.md`, the sub-plan {{sub-plan}}, {{decisions}}, the issue {{issue}}{{and the PR}}.

**This wave:** {{its mantra, in a line}}. Don't: {{its don'ts}}.

## The goal
{{goal}}

Acceptance criteria:
- [ ] {{criterion}}

Done means every box is ticked, or named in your report as not done.

**What stops it:** at most 3 fix rounds{{, and a budget: <a time or step limit>}}. If the work outgrows it, report and stop.

## Where you work
- {{repo}}, in your own worktree `{{worktree}}`. Never `cd` into another repo or worktree, and read other repos by path.
- Your base, on a line of its own:

  Base: origin/{{base branch}}

  **No Base line, no work:** if it's missing, stop and ask your parent (`NEEDS_CONTEXT`); never fall back to the default branch on your own.
- First thing: `git fetch origin {{base branch}}`, then `git switch --no-track -c {{branch}} origin/{{base branch}}`.
- Already there: {{inherited: commits, uncommitted or unpushed work, or "nothing"}}.
- Push with `git push origin HEAD:refs/heads/{{branch}}`, then check it with `git ls-remote --heads origin {{branch}}`.
- Read git config with `git config --get <key>` or `git config --list`. `guard-bash` refuses writes to any key but a short list (`user.name`, `pull.rebase`, `branch.<name>.merge` and the like): ask Alex to set any other.
- PR: {{"open a draft PR into <base>, with its release note" or "none: your parent merges your branch into <branch>"}}. Once it's marked ready, turn on Auto-fix for it (`set_monitor`), as `worktrees-branches-prs.md` says.
- Tracking: {{issue}}. Commit messages end with `Refs {{issue}}`.

## What you own
- {{files and folders}}

## What you must not touch
- {{files, folders and other repos}}
- Keep these interfaces and invariants: {{…}}

## Steps
Only the steps whose order or safety matters (branches, pushes, kit files, the printer, anything shared); the goal and its checks cover the rest.
1. {{step}}. Check: `{{command}}`.

- **Test first** (`engineering.md`, "Test first"): each change a test can check gets its test first, run and seen failing, committed before the change; its failing output goes in the PR body. The review checks the order.
- **Builds and tests** run as plain one-line commands, long ones in the background (`sandbox-and-commands.md`). Build slot: {{granted by your parent, or "none: don't build"}}. CI budget: {{…}}.
- **Snapshots:** {{the snapshots this change re-records and confirms, with the filter that selects them, or "none"}}. Never run the full matrix locally; CI runs it once a PR into `main` is ready, and weekly on `main`. Skipping a snapshot run needs Alex's OK, asked through your parent.
- **Refresh points:** after each push. Check for a message from your parent before you start the next step.
- **Rulings:** when you decide something this brief leaves open, write `Ruling: what — why — cost if wrong` on {{issue}}. If it changes the goal or another session's files, ask instead (`NEEDS_CONTEXT`).

## Helpers
You may split your work when the pieces are truly separate (`coordinating-sessions.md`, "Splitting the work"):
- a **subagent** for a bounded piece that comes back in the same turn: reading, research, a review, or a disjoint set of files;
- a **sub-session** only for a deliverable of its own, titled by the naming rule, and only on a turn the user began. Otherwise, propose a card and tell your parent.

One writer per file. You own your helpers' results and check them before you report. They inherit these rules and your limits, and their briefs say so.

## How to finish
1. Self-review `git diff {{start}}..HEAD` with the `code-review` skill at medium, and fix what it finds.
2. `./scripts/check.sh` passes, and so does the worktree's own docs check: `python3 tools/docs/check.py . --strict` in forge, `python3 scripts/docs-check/check.py . --strict` elsewhere, the kit release's copy.
3. A docs pass over what you touched: status lines, links, related docs.
4. Your report on {{issue}}{{and the PR body}}.
5. Report to your parent with `SendMessage` (`to` = `{{parent id}}`), in under 15 lines that link the full report rather than paste it:
   - first, a status: `DONE`, `DONE_WITH_CONCERNS` (your doubts come next), `BLOCKED` (what blocks you, and what would unblock it) or `NEEDS_CONTEXT` (your question, and your best guess);
   - the branch and its pushed SHA, from `ls-remote`;
   - what changed, by file or folder;
   - each check, with its command and result;
   - every Ruling line, again;
   - what's not done, and why;
   - anything for another session or for Alex;
   - every issue, PR, release, run and commit as its full GitHub URL, never a bare `#N`.

Fixes come back to you as numbered lists, at most 3 rounds. Report each round the same way.

After the merge: {{"nothing more; your session may be archived" or "work left: send your report and the next step before it merges"}}.

---
This brief is `{{parent folder}}/docs/briefs/{{file}}`, in your parent's own folder. If you edit it, use the Write or Edit tool, never the shell: it sits outside your worktree, where you run no shell commands.
