# Worktrees, branches and pull requests

## Worktrees
- **Main checkouts stay on `main`,** clean and up to date. Work happens in worktrees under `<repo>/.claude/worktrees/<name>`.
- **Every session that writes gets its own worktree,** cut from the branch it continues. Read-only sessions may share a checkout.
- **Continuing unfinished work:** point the session at the worktree that holds it, not at a fresh one, and say in the brief what's uncommitted there.
- **Before starting or briefing a session,** check `git worktree list` and each related worktree's `git status`:
  - uncommitted or unpushed work;
  - whether the branch is behind its base.
- **A session cleans up after itself** (Alex, 2026-12-17): once its PR has merged and its parent says it's done, it runs `~/Development/forge/tools/claude/finish-worktree.sh <its worktree>`, with the sandbox off, typed by that `~/` path. The helper refuses, changing nothing, when the worktree has uncommitted changes or commits that aren't merged, and names them; otherwise it removes the worktree, deletes its own branch (no other) and prints `git worktree list`. Ignored files (`Config/Signing.local.xcconfig`, build output) go with the worktree. A worktree cut from an integration branch adds `--base origin/<that branch>`; the base must be a remote branch.
  - **A raw `git worktree add` or `remove` runs with the sandbox off** (`dangerouslyDisableSandbox: true`); `guard-bash` refuses a `remove` otherwise (check 10).
  - A plain `git worktree remove --force`, sandbox off, only when everything uncommitted in it is a stale copy and nothing is unpushed, and its parent agrees, from the evidence (dirty files compared with `main`, commits compared with merged PRs). `guard-bash` refuses a forced removal that would lose unpushed commits.
  - Never another session's live worktree, and never one with unpushed commits.
  - Removing its worktree is its last action, since the session has no folder afterwards: it reports first, and the parent logs the result from `git worktree list`.
  - An empty `.claude/.cc-writes` folder may stay behind (the app's, which the sandbox can't delete). Leave it: the director removes it when archiving the session.

## Branches
- **One branch per deliverable,** named for its Conventional Commits type: `feat/…`, `fix/…`, `docs/…`, `chore/…` (a deny rule refuses pushes to `claude/`). Name it before the first push.
- **Session branches (`claude/…`) are scratch.**
  - Push to the deliverable's branch explicitly: `git push origin HEAD:refs/heads/feat/x` (a deny rule refuses a bare `git push`). Then check that the PR's head SHA matches `git rev-parse HEAD`.
  - A helper's branch merges into the deliverable's branch, never into `main`. A parent that merges it without a PR deletes its GitHub branch in the same step: `gh api -X DELETE repos/h3ckman/<repo>/git/refs/heads/<branch>`.
- **A wave works on one integration branch per repo** (Alex, 2026-12-15): the director or the effort's manager cuts it (`feat/<wave>`, such as `feat/phase-0c`), with the plan committed there. Each session cuts its own branch from it, and its PR targets the integration branch. The same session reviews and merges each one in. Once its own PR merges (into the umbrella branch or `main`), the branch is retired: if it's in the Shared branches ruleset, Alex takes it out first; then the manager or director who cut it deletes it (`gh api -X DELETE …`, as for a helper's branch).
- **A project's waves land on one umbrella branch** before `main` (Alex, 2026-12-15): for the UI overhaul, `feat/ui-overhaul`. Each wave's integration branch merges into it through one PR, which runs CI once; the umbrella branch goes to `main` when Alex calls the project done.
- **Never rename the branch of an open PR:** GitHub closes the PR.
- **Stale branches** show up in each repo's weekly report (its `branches` listing, which deletes nothing); clear them at the plan pass. Local ones go by hand: `~/Development/forge/tools/claude/prune-branches.sh --apply` in the main checkout, after a dry run.
- **Stacking:** stack a branch on another only when it needs the other's unmerged work.
  - When the base moves, merge it into the stack.
  - Once the base merges, retarget the stacked PR to `main`.
- **Kit releases** (D-66) reach each repo's `main` by the Kit release workflow's PRs, and no other way (Alex, 2026-12-19). A live umbrella or integration branch takes a release when it next merges `main`: the one-time crossing, run with the sandbox off (`sandbox-and-commands.md`, "Crossing a kit release").

## Pull requests
- **One PR per deliverable, and as few as possible.** Batch like work into one session and one PR: macOS CI is scarce and shared.
- **Draft while it changes** (`gh pr create --draft`). Run the tests locally, then:
  - mark it ready once: `gh pr ready N`;
  - set auto-merge, as below.
- **Merges are squash merges** (Alex, 2026-12-15): `gh pr merge N --auto --squash --match-head-commit <the SHA you reviewed>`. `main` takes squash only, titled with the PR title, so the commit on `main` is "<PR title> (#N)" (GitHub's ruleset on `main` allows squash only).
  - Except `main` into an umbrella or integration branch (Alex, 2026-12-16): `gh pr merge N --repo <owner/repo> --merge --match-head-commit <SHA>`, so the branch records `main` as a parent.
- **Never push just to see whether CI passes.** When CI fails for infrastructure reasons, re-run it instead of pushing again. Turning off a workflow or cancelling a run is Alex's: name the command in your report and leave it to him.
- **Docs-only PRs** (only `.md` files and `docs/`) skip CI: run the local docs check, then `gh pr merge N --admin --squash` (`guard-bash` denies `--admin` for anything else).
- **Every PR:**
  - has a release note;
  - references its issue;
  - says how it was checked and what's not done;
  - carries no Claude attribution.
- **Reviews:** Alex reviews checkpoints and anything that changes what people see. The director or the effort's manager reviews everything else before it merges.
- **Auto-fix:** once a child's PR is ready, the child turns on Auto-fix for it (`set_monitor`). Then CI failures, merge conflicts and review comments wake that child, not its parent. If auto mode refuses it, don't retry: say so in your report, and your parent or Alex turns it on.

## Integration
- **Worktrees don't prevent conflicts.** When several branches land close together, merge them in order, foundations first.
- **Check the combined result, not each piece:**
  - review the combined diff for duplicated helpers and clashing names;
  - run the tests on it, not only on each branch.
- **Keep `main` releasable.** After a wave merges, check its run on `main` (in an Apple repo, dispatch one: `gh workflow run apple.yml --ref main`), and fix a red one before starting new work.
