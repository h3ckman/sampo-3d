# CI and the Mac

Mac CI runs for releases, weekly on `main` and on demand, never on every PR push or merge (forge D-70). The one exception: forge-ios's Mac tests run on every push to a pull request into `main`, drafts included, as its required check `App / required`, on GitHub's free runner; the job stops at the first failure, and a new push cancels the run still going (Alex, 2026-12-23, h3ckman/forge#377).

## Before "ready"
- **PRs run Linux checks.** Before you mark a PR ready, run on the Mac the Apple checks the change touches. The PR body lists each command, pass or fail, and the Xcode version; no logs.
- **Dispatch the Mac workflow** (`gh workflow run apple.yml --ref <branch>`) when the Mac can't run the checks (no build slot, under 20 GB free) and for any change to CI or a release.
- **Pin and dependency bump PRs** get one dispatched Mac run before they merge.

## One Xcode
- CI and the Mac use the same Xcode, named with its runner image in each workflow.
- Tools versions (`swift-tools-version`) and deployment targets never exceed that Xcode. Before raising one, check GitHub's `actions/runner-images` readmes, not memory.

## Waiting on CI
- Wait through Auto-fix, or `gh run watch <id> --exit-status` in the background; never a polling loop.
- A job GitHub cancelled for lack of runners gets one re-run, and doesn't count as a failure.
- Tell your parent when a wait passes 30 minutes.

## Workflow files
- Each repo has at most four: `ci.yml`, `apple.yml`, `release.yml` and `weekly.yml` (forge also keeps the reusable files it publishes). A new job goes into one of them, never into a new file.
- A title or description edit runs only the release-note check; a job that a ruleset makes required is never skipped on an edit: a skipped job reports success and replaces its earlier result (`ci.yml`'s header says what an edit runs).
