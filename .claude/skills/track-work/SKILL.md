---
name: track-work
description: Track Forge-family work in GitHub issues and the Forge Project (D-37). Use at the start of any piece of work in forge, forge-ios, forge-android, SlicerKit, sampo-3d (formerly ViewportKit), or h3ckman/OrcaSlicer, when it moves forward across sessions, and when it's finished; also when writing commit messages or closing comments there.
---
Follow `docs/guides/github.md` in the forge repo (`~/Development/forge`). In short:

1. **Before the work:** find its issue (`gh issue list -R h3ckman/<repo> --search "<words>"`), or open one with
   `~/Development/forge/tools/github/track.py open <repo> "<title>" --type <task|bug|feature|research|docs|idea> --area <area> --size <S|M|L> [--milestone "<milestone>"] --parent forge#<initiative> --what "<what and why>" --done "<item; item>" --links "<links>"`.
   Title: what changes, plain words, no prefix. One `type:`, any `area:` from `tools/github/labels.tsv`. Milestones (versions) per repo are listed in the guide. Every issue goes under one initiative (`gh issue list -R h3ckman/forge --label initiative`); open a new initiative only for a new outcome.
2. **Starting:** `~/Development/forge/tools/github/track.py start <repo>#<n>` (In progress, this week's iteration, Start date).
3. **Across sessions:** `~/Development/forge/tools/github/track.py note <repo>#<n> "<what moved, what's next, what blocks>"`.
4. **Every commit:** a first line under ~72 characters; a body saying why; the trailer `Refs h3ckman/<repo>#<n>` (`Fixes …` on the finishing commit). No Claude attribution. In h3ckman/OrcaSlicer: one topic per commit, OrcaSlicer's message style.
5. **Every PR:** fill the template's `release-note` block: one line per change for the people who use it (`New:`, `Improved:`, `Fixed:` or `Under the hood:`), or `none` (D-57, `docs/guides/releases.md`). The required `release-note / check` fails without it.
6. **Finished:** `~/Development/forge/tools/github/track.py close <repo>#<n> --did "<outcome>" --commits "<shas>" --docs "<files, D-xx>" [--not-done "<…>"] [--followups "<repo>#<n>"]` (Done, Target date). Dates and Product are never set by hand; `track.py sync` fills any that are missing.
7. **Links:** roadmap lines link their issues; decisions link the issue that raised them. No session log (D-46): what you learned and cross-repo notes go in the closing comment (step 6), version bumps in the release note (step 5), open questions in new issues.
8. **Docs pass (D-46):** end every session with a docs pass on what you touched: status lines, links, finished plans to `docs/plans/done/`. Check with `python3 ~/Development/forge/tools/docs/check.py <repo>`.

**Running the commands:** run each as one plain line, typed with `~/` as above, never piped and with no `cd` (the kit's exclusions run `gh` and `~/Development/forge/tools/github/track.py` outside the sandbox), and check the output. If GitHub is out of reach, run them in Alex's Terminal panel, or list the exact lines for Alex to paste at the end of the turn.

**Allowed without asking:** opening, labelling, noting, and closing issues and setting Project fields on h3ckman repos (Alex's standing request). **Ask first:** posting anywhere else (OrcaSlicer upstream, other people's forks), creating repos, deleting issues.

Keep it light: one issue per meaningful chunk (not per commit), small fixes can ride on an existing issue, and nothing here should need Alex's attention unless he wants it.
