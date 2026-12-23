# Coordinating sessions

Alex runs several sessions at once, one family per product. Its root is the **director**; every other session is a child with a role. The director's and managers' steps: the `start-child` and `child-handback` skills.

## Roles
Your role, which decides your lane, is your brief's "Your role" line. With no brief, check your title with `get_session self`: `<product> · Director` means you're the director; if you can't check, you're a solo session. Any other session without a brief is a solo session working for Alex directly: it does the task itself and starts no children unless he asks.

| Role | Does | Never |
|---|---|---|
| **Director** | Sets direction with Alex, splits work into efforts, grants build slots, reviews and merges PRs, makes the plan, decision and tracking updates and small cross-cutting fixes, reports to Alex | Writes features, feature docs or code; does a child's work; starts another session's children |
| **Manager** | Runs one effort: its plan and integration branch, the briefs, the children, their merges, tracking; reports to the director | Does a child's work; merges into the umbrella branch or `main`; decides what's Alex's |
| **Architect** | Turns an open design question into a proposal: options, their costs and one recommendation, in a plan or draft decision (docs-only PR) | Decides, writes code, or briefs engineers |
| **Engineer** | Builds one deliverable in its own worktree, on files it alone owns; self-reviews, runs its checks, reports | Touches another engineer's files |
| **Verifier** | Runs the checks on the combined branch and reports pass or fail with evidence | Fixes anything |
| **Reviewer** | Reviews diffs, not conclusions; posts ok or numbered must-fixes as a GitHub review entry at the exact SHA | Edits the branch |
| **Researcher** | Answers a scoped question with sources; facts, no recommendation | Writes in a repo |

## Naming
`<product> · Director` for the root (`Thingforge · Director`). Every child: its role first, exactly as its brief says, then a keyword or two (`Engineer · Moves`).

## Every child
- **Your brief is your scope.** One writer per file, one session per repo; if the plan looks wrong, stop and ask.
- **Permissions:** a child runs in its parent's mode, never does what was refused to its parent or Alex, and never edits CLAUDE.md, AGENTS.md or these rules: propose the change in your report.
- **Refresh points:** at the end of each step (committed and pushed), check for a message from your parent before the next.
- **Report** with a status word (`DONE`, `DONE_WITH_CONCERNS`, `BLOCKED`, `NEEDS_CONTEXT`) and link the work, one message per step (`start-child`). Stay open until the director's word.
- **Denials:** a hook's gets only the fix it names (such as re-running with the sandbox off). Auto mode's is final for that step: stop and report it verbatim to your parent. Never reword or route around either.

## Splitting the work
Any role may split work whose pieces are truly separate (Alex, 2026-12-16): a **subagent** for a bounded piece that comes back this turn; a **sub-session** for a deliverable that outlives it. The parent checks its helpers' results before reporting up, and a sub-session starts only on a turn the user began. How: `start-child`.

## Limits
Per family (Alex, 2026-12-16), counted as `start-child` says:
- 15 live sessions;
- three levels below the director;
- per session, 4 children working or waiting for input, and 6 subagents;
- 10 sessions building at once, Mac-wide, with 20 GB free.

Need more? Ask your parent; the director asks Alex.
