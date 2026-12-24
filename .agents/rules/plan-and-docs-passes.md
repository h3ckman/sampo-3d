# Plan passes and docs passes

## Plan pass (the director or a manager)
Run one at the start of a wave, when a checkpoint lands, and when Alex changes direction:
- **Check the plan:** re-read it and its issues against what's merged and what's in flight.
- **Read every repo's weekly report:** `gh search issues --owner h3ckman --label weekly-maintenance --state open`, and turn each finding into a fix, an issue or a line in the plan.
- **Update the records:**
  - status lines;
  - checkboxes and the roadmap;
  - changed decisions: the decision's file and its index row, in the same change.
- **Finished plans** move to `docs/plans/done/` with an Outcome line. Plans are never deleted.
- **Write down the next wave:** which sessions, their branches, the folders each owns, and the order.
- **Tracking:** add one progress note to the umbrella issue.

## Docs pass
- **Every child** ends with a docs pass over what it touched:
  - status lines;
  - links;
  - related docs that now contradict it;
  - finished plans.

  Docs stay in size (`files-and-output.md`).
  Run the repo's docs check before committing (the kit release's copy, `python3 scripts/docs-check/check.py .`; in forge, its source, `python3 tools/docs/check.py .`); the pre-commit hook runs it too, as `scripts/check.sh --staged`.
- **The director** does a docs pass across the repos at the end of each wave:
  - README status lines and product tables;
  - roadmaps and plans that are behind releases;
  - decisions that are behind what shipped;
  - broken links.

  One docs PR per repo, merged at once.
- **No session logs.** What a session learned goes in its issue's closing comment, and open questions become issues.
