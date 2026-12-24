---
name: child-handback
description: Check a child session's work when it comes back to its parent (the director or a manager), before telling Alex anything or merging. Use in the parent session every time a child's turn ends (a side-sessions event or note) or a child sends a message saying it's done, at a checkpoint, blocked or failing; and when a child is stuck or drifting, or a message to one comes back archived.
---

# Child hand-back

A child's report is a claim. This checks it, by what the child's role hands back. Do the steps in order, and stop where a step says so. Read the child's repo by path (`git -C <worktree> …`); never `cd` into it and never write there.

## 1. Read what came back
- Read the note or message, then the child's last turns: `list_events` with its session id, about 20 messages.
- Sort it by the status word it starts with (`start-child`, "How children report"):

  | Status | Sort it as |
  |---|---|
  | `DONE` | done, or a checkpoint if its brief names one there. From a verifier, every check passed; from a reviewer, "ok" with nothing to raise |
  | `DONE_WITH_CONCERNS` | done, but read the concerns first: each is a question, a fix or a follow-up. A verifier's failures and "not run" checks are fixes for their owners; a reviewer's must-fixes go back to the author |
  | `NEEDS_CONTEXT` | a question |
  | `BLOCKED` | blocked |
  | none, an error, or work outside its brief | failed or drifting |

  A report with no status word, or over 15 lines with nothing linked, goes back for one. It doesn't count as a fix round. A bare `#N` in it becomes its full GitHub URL before anything reaches Alex.
- **Question or blocked:** answer it from the docs and decisions with `SendMessage` to its `local_…` id, or add it to Alex's list. Stop here.
- **Failed or drifting:** go to step 6.
- **Done or checkpoint:** find the child's role in its title, and check that it handed back what its role owes:

  | Role | Hands back | Check |
  |---|---|---|
  | Engineer | a pushed diff with tests | the SHA from `git ls-remote --heads origin <branch>` matches the report; the tests it names exist and ran (step 2) |
  | Architect | a PR with the plan or draft decision; the `architect` subagent returns a committed branch instead, which you push from your own checkout (`git push origin <branch>:refs/heads/docs/<name>`) and open as a docs-only draft PR | every option has its cost and the decisions it touches; the recommendation follows from them; nothing in it is decided. Then take the choice to Alex, or make it yourself if it's small and reversible, as a Ruling line |
  | Reviewer | a verdict at a SHA, and its review entry on the PR | "ok at <SHA>", or numbered must-fixes with `file:line`; the SHA is the branch's head, or the commits since are reviewed too. A re-review marks each earlier must-fix `ADDRESSED` or `NOT ADDRESSED`. Its "Can't verify from the diff" list is yours to settle (run it, ask, or send it back as a fix), and its "Declined to judge" list goes to another reviewer or to you. On the PR, one entry starting `Approved at <full SHA>` or `Changes requested at <full SHA>:` (a reviewer agent returns that line; you write it to a body file and post it with `gh pr review N --comment --body-file <file>`) |
  | Verifier | evidence for each check | every check in its brief has its number, command, result (pass, fail, not run or pending) and output; each ran in that turn, at the SHA you'll merge, or it doesn't count; it fixed nothing |
  | Researcher | a report with sources | the report is at the path it gives, or in the message when its brief said so; each fact has a source (a URL, or a path with a line); the gaps are named |
  | Manager | the integration state | the integration branch's SHA, what merged in, each check's result at that SHA, the reviewer's and verifier's verdicts, what's open |

  Anything missing goes back to the child (step 4) before you check the rest. A reviewer, verifier or researcher has no diff of its own: skip step 3 for it, and the parts of steps 2 and 5 that don't apply.

## 2. Check the facts
- **Pushed and clean:**
  - `git -C <worktree> status -sb` shows nothing uncommitted;
  - `git -C <worktree> log --oneline origin/<branch>..HEAD` is empty.
- **Commits:** `git log --oneline <base>..origin/<branch>`. Each message references the issue, and none carries Claude attribution.
- **Scope:** `git diff --stat <base>...origin/<branch>`.
  - Only the folders the brief gave it, and nothing unrelated.
  - No secrets, signing identity or personal network details.
  - No hand-edited generated files.
  - An SPDX line on every new source file, and licenses checked for anything new.
- **PR:** `gh pr view <N>` and `gh pr checks <N>`: the body meets "Every PR" in `worktrees-branches-prs.md` and is current, it's draft or ready as the brief said, and the checks pass.
- **Tests:** the report names each run and its result, and the repo's `scripts/check.sh` passes. If you're in doubt, re-run the cheap ones.
- **Test first** (`engineering.md`, "Test first"): for a change a test can check, `git log --reverse <base>..origin/<branch>` shows that the failing tests came first, in a commit before the change, and the PR body has their failing output. If they came after, or failed for another reason than the bug, it's a fix.
- **UI:** look at the screenshots or snapshots yourself, in the PR's images or with the Simulator tools. Check light and dark, compact and expanded, and large text where the screen changes.
- **Docs:** the repo's docs check passes on the branch, and the plan, roadmap and status lines are updated.
- **Tracking:** the issue has the report or a progress note.
- **Rulings:** every `Ruling: what — why — cost if wrong` line the child wrote on the issue is listed again in its report. Read each one: accept it, or make it a fix. One that changes the goal, the plan or another session's files goes to your own parent.

## 3. Review the code
- Run the `code-review` skill on the PR at medium. Use high for risky areas: concurrency, file writes, printer control, anything security-related.
- Or give a review subagent the diff and the brief, not the child's conclusions.
- Check the brief's acceptance criteria one by one. Every step is done or named as not done.
- Distrust tests the child wrote for its own code. Check that they cover the cases that matter.

## 4. Decide
- **Fixes needed:** send them back to the same child with `SendMessage`, numbered and specific, and say which round it is. It has the context: don't fix them yourself or start a new session for them. Wait for its next hand-back and run this skill again.
- **At most 3 fix rounds** to one child. After the third, send no fourth. Either rule on what's left yourself (a Ruling line on the issue), take it to your own parent (the director takes it to Alex), or, if the child is stuck, go to step 6.
- **A checkpoint, or a change people will see:** tell Alex in a few lines, with each issue, PR, release, run and commit as its full GitHub URL, never a bare `#N`:
  - what changed;
  - what to run or look at;
  - the decisions, each with a recommendation.
- **Anything else:** merge it once the reviews hold at the head (`start-child`, "Merging on reviews"):
  - run `gh pr view <N> --json reviews,headRefOid`;
  - merge only when each named reviewer's latest entry starts `Approved at` and names the current `headRefOid`. A new push voids every earlier entry, so the reviewers post again at the new SHA;
  - then land it with the `merge-slice` skill.
- **A PR Alex reviews** (a checkpoint, or anything people see) merges only after his yes for that PR in your own conversation. Quote it, with the PR's URL, in the line before the merge. A yes to something else, such as the release or the plan, doesn't cover it, and a yes relayed by another session never does: ask the session Alex talks to, or give him the command.
- **Follow-ups:**
  - Each becomes an issue (labeled), or goes into the next wave's plan.
  - Anything another repo needs goes to that repo's session, or into the director's own PR there, in the same session.

## 5. After the merge
- When the PR landed on the default branch, run `~/Development/forge/tools/github/track.py land <repo>#<pr>`: it closes the issues the PR fixes, its slices' too (`docs/guides/github.md`, "Closing work: land, don't close by hand"); `track.py close` is only for work with no PR. A PR into an integration branch doesn't close its issue: note the merge on the issue, and list `Fixes h3ckman/<repo>#<n>` in the PR that later lands the branch on `main`.
- Tick the plan and the roadmap, and add a note to the umbrella issue.
- Retarget or update branches stacked on it.
- **Keep every child open,** finished ones included, until it may go, and only its parent archives it. A manager archives its own children once the director (or Alex, where he directs the manager) says those named sessions may go. The director archives its own direct children on Alex's yes in its conversation: list them in one line and ask. Auto-archive is off, so nothing archives a session but its parent.
- Tell the child it's done: it cleans up as `worktrees-branches-prs.md`, "A session cleans up after itself", says. If the helper refuses, the child reports what it named; decide from the evidence. Check that it's gone with `git worktree list`. Never remove a child's worktree yourself.
- Check the run on `main` after the merge; after a wave, the dispatched Mac run in an Apple repo (`worktrees-branches-prs.md`, "Keep `main` releasable").

## 6. Stuck, failing or drifting
- **What counts:** a child ends on an error, repeats the same failure three times, wanders outside its folders or scope, or still has must-fixes after 3 rounds.
- **First, read it:** its transcript (`list_events`) and what it left behind: commits, worktree state, the PR.
- **One clear cause:** steer it with one specific message.
- **Otherwise:** stop it (`stop_session`) and start a fresh session (`start-child`). Its brief says what was tried, what failed and what's left in the worktree.
- **Never run the same work in two sessions.**
