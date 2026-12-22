---
name: merge-slice
description: Land one child's slice into its integration branch (or main): check the diff's scope against the brief, look at screenshots for UI changes, squash-merge at the reviewed SHA, re-arm auto-merge when the head moves, tell the child to clean up, and note it in tracking. Use in the director or a manager once child-handback has passed a child's PR, or a helper agent's branch, and it is ready to merge.
---

# Merge a slice

One child's work, one merge. `child-handback` has already checked it (status, diff, tests, reviews at the head); this is the landing. Do the steps in order and stop where one fails. Read the child's repo by path (`git -C <worktree> …`); never `cd` into it and never write there. Every PR, commit and issue you name to Alex is its full GitHub URL.

## 1. Before you merge
- **Checks passed:** `child-handback` steps 1 to 4 ran on this head, and the decision was "merge". If they didn't, run it first. Don't repeat its checks here.
- **The SHA you reviewed is the head:** `gh pr view <N> --repo h3ckman/<repo> --json headRefOid,baseRefName,reviews`. The base is the brief's integration branch (or `main`), and each named reviewer's latest entry starts `Approved at <that headRefOid>`. A newer head voids the entries: review again first.
- **Scope:** `gh pr diff <N> --repo h3ckman/<repo> --name-only`, against the brief's "What you own". A file outside it is a must-fix back to the child, or a Ruling of yours on the issue; never a silent merge.
- **UI changes:** open the snapshot pictures or screenshots the PR changes (`.png` files in the diff, or the ones its body links) and look at them. Anything people will see goes to Alex before it merges (`worktrees-branches-prs.md`, "Reviews").

## 2. Merge
- **A PR (the usual case):** mark it ready once, then squash at the reviewed SHA:
  1. `gh pr ready <N> --repo h3ckman/<repo>`
  2. `gh pr merge <N> --repo h3ckman/<repo> --auto --squash --match-head-commit <reviewed sha>`
- **The head moved after you armed it** (the child pushed a fix): auto-merge refuses the new head. Run `child-handback` on the new commits, then arm it again at the new reviewed SHA with the same `gh pr merge … --match-head-commit <new sha>`.
- **`main` into an integration or umbrella branch** is a merge commit, not a squash: `gh pr merge <N> --repo h3ckman/<repo> --merge --match-head-commit <sha>`.
- **A helper agent's branch, with no PR** (an `engineer` or `architect` agent's, in your own worktree): squash it into your branch (`git merge --squash <branch>`, then `git commit -m "<title>" -m "Refs h3ckman/<repo>#<n>"`), run the brief's checks, and push your branch explicitly (`git push origin HEAD:refs/heads/<your branch>`). If the helper's branch was ever pushed, delete it on GitHub in the same step: `gh api -X DELETE repos/h3ckman/<repo>/git/refs/heads/<branch>` (GitHub never deletes a branch merged without a PR). Then delete it locally: `git branch -D <branch>`.

## 3. After it lands
- **Confirm the merge:** `gh pr view <N> --repo h3ckman/<repo> --json state,mergeCommit`: `MERGED`, with its merge commit.
- **Tell the child it's done,** with `SendMessage`: it runs `~/Development/forge/tools/claude/finish-worktree.sh <its worktree>` with the sandbox off (`--base origin/<integration branch>` when it was cut from one), and reports what it printed. Never remove its worktree yourself; `child-handback` step 5 covers what the helper may refuse.
- **Tracking:** a PR merged into the default branch gets `~/Development/forge/tools/github/track.py land h3ckman/<repo>#<pr>`, which closes the issues it fixes. A slice merged into an integration branch gets one note on its issue, linking the PR and its merge commit as full URLs: `~/Development/forge/tools/github/track.py note h3ckman/<repo>#<n> "<one line>"`. A PR into an integration branch doesn't close its issue: list `Fixes h3ckman/<repo>#<n>` in the PR that later lands the branch on `main`.
- **Branches stacked on it:** merge the new base into each, or retarget them (`worktrees-branches-prs.md`, "Stacking").
