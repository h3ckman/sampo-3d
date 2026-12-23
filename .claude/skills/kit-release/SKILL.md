---
name: kit-release
description: Cut a kit release (kit-vX.Y.Z) as forge's plans/done/kit-releases.md, "Cutting a release", says - the version PR, the wave boundary, the dry run, Alex's approval, the hand syncs, the pulls, the install and the note. Only Alex starts it, as /kit-release <X.Y.Z> <issue>, in the director's session in forge.
disable-model-invocation: true
---

# Cut a kit release

Arguments: `$ARGUMENTS`, the version (`X.Y.Z`) and the release's tracking issue in forge (`<N>`). If either is missing, ask Alex for it and stop.

The checklist is forge's `docs/plans/done/kit-releases.md`, "Cutting a release"; how the workflow behaves is `docs/guides/claude-config.md`, "Releases". Read both first: they win over this file. These are its steps in its order, each with its command. Run the `gh` and `git pull` commands as plain one-line commands (`sandbox-and-commands.md`), and stop at any step that fails: a release half-out is worse than one not started. Every PR, run and release you name to Alex is its full GitHub URL.

## 1. The version PR
- Read `tools/claude/CHANGELOG.md`'s `## Unreleased` against `git log kit-v<last>..origin/main -- tools/claude tools/docs` (the last tag: `git describe --tags --match 'kit-v*' --abbrev=0 origin/main`). Every change since the tag has a line; add what's missing.
- Pick major, minor or patch by D-66's rule (during a freeze, a patch carries fixes only). If `X.Y.Z` doesn't follow from it, tell Alex and stop.
- In a worktree cut from `origin/main`, rename `## Unreleased` to `## X.Y.Z`, then open the PR and land it as any PR (`worktrees-branches-prs.md`): branch `chore/kit-X.Y.Z`, title `Kit X.Y.Z`, release note `Under the hood: Kit X.Y.Z.`, `Refs h3ckman/forge#<N>`. The workflow refuses a version with no entry on `main`.

## 2. (Dropped)
No branch needs to be in a "Shared branches" ruleset (h3ckman/forge#273): releases target `main` only.

## 3. The wave boundary (minor and major releases)
- No child may be part-way through work on a branch older than the release. Check every live session in the family (`list_sessions` with `{"linked": true}` from the director) and each repo's worktrees (`git -C ~/Development/<repo> worktree list`, then `git -C <worktree> status --short` and `git -C <worktree> log origin/main..HEAD --oneline`).
- If one is mid-work, wait, or ask Alex whether to release anyway. A patch doesn't wait.

## 4. The workflow: dry run, then the real run
1. `gh workflow run kit-release.yml --repo h3ckman/forge -f version=X.Y.Z -f issue=<N>`
2. `gh run list --workflow kit-release.yml --repo h3ckman/forge --limit 1`, then `gh run watch <run id> --repo h3ckman/forge --exit-status`, then read its summary (`gh run view <run id> --repo h3ckman/forge`): the drafted notes, the targets, and each target synced and checked. Anything red: stop and fix it in a PR first.
3. `gh workflow run kit-release.yml --repo h3ckman/forge -f version=X.Y.Z -f issue=<N> -f dry_run=false`
4. **Ask Alex to approve** the `kit-release` environment on that run, with its URL. Only his approval reaches the App's key; never approve it for him.
5. Watch the run until every target's PR has merged or is handled (`gh run watch …`, then `gh pr list --repo h3ckman/<repo> --head kit/X.Y.Z/main` per repo). A PR whose checks fail stays open and fails the run: fix it in that repo's session.

## 5. Hand syncs: forge-business and OrcaCore
- Each gets its own session and one PR. Alex runs, from a terminal, for that session's worktree:
  - forge-business: `~/Development/forge/tools/claude/sync-check.sh --release kit-vX.Y.Z --hooks --to <worktree>`
  - OrcaCore: `~/Development/forge/tools/claude/sync-check.sh --release kit-vX.Y.Z --to <worktree>` (no `--hooks`)
- Hand him those lines, one per line, with the worktree paths filled in.

## 6. Pull every main checkout, the same day
- For each repo, `cd ~/Development/<repo>` in a call of its own, then a plain `git pull --ff-only` (outside the sandbox).
- Then `~/Development/forge/tools/claude/sync-check.sh --check`: every line `same`. Running sessions take hooks and skills from the main checkout, so until it's pulled they run the old ones.

## 7. The user part
- If the release changed the user part (`guard-bash`, the settings fragment, the user's rules), ask Alex to run `~/Development/forge/tools/claude/install.sh --release kit-vX.Y.Z`, then check with `~/Development/forge/tools/claude/install.sh --check`.

## 8. The note
- One progress note on the release's issue, linking the release and every PR as full URLs: `~/Development/forge/tools/github/track.py note h3ckman/forge#<N> "<one line>"`.
