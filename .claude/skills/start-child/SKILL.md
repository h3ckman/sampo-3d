---
name: start-child
description: Use in the director or a manager whenever it hands a deliverable to a new child session (a manager, engineer, architect, reviewer, verifier or researcher), and for a parent's standing rules - the director's job, writing a brief, who owns what, refresh points and tracking. --dry-run writes a sample brief to $TMPDIR and starts nothing.
argument-hint: "[--dry-run] <role> <keyword> [keyword]"
---

# Start a child

Starts one child session the way the roles in `.claude/rules/coordinating-sessions.md` need: a role-first title, a brief from the role's template, the role's model and effort, and the limits checked first. Do the steps in order, and stop where a step says so. After the steps come the rules a parent keeps while its children work.

**Roles:** `manager`, `engineer`, `architect`, `reviewer`, `verifier` and `researcher`, one template each in [`templates/`](templates/). There's no director template: the director has no brief, because Alex directs it (below, "The director and managers").

For a bounded piece whose result comes back in the same turn, use a subagent instead: the `engineer`, `architect`, `reviewer`, `verifier` and `researcher` agents. Each but the researcher runs in a worktree of its own, behind `hooks/agent-guard.sh`, and needs one line in its dispatch, on a line of its own, or it stops and asks:
- `Base: origin/<branch>` for an engineer or architect, which branch from it, commit, and return the branch: you merge it, or push it with `git push origin <branch>:refs/heads/<type>/<name>` and open the PR;
- `At: <full sha>` for a reviewer or verifier, which check that SHA out and report on it.

This skill is for a deliverable of its own that outlives your turn.

## 1. Check the limits
Before you start or propose anything:
- List the family's live sessions: `list_sessions` with `{"linked": true, "limit": 50}` (the default lists 20, which a family and its archived rows can pass), plus this session. Each row's `startedBy` names its parent.
- Count, with the new child added:

  | Limit (`coordinating-sessions.md`, "Limits") | Breaks when |
  |---|---|
  | 15 live sessions per family, the director included, idle ones too | the family would have 16 |
  | three levels below the director | the child would sit four levels below it (count `startedBy` links from this session up to the director, then add one) |
  | 4 child sessions working at once per session | this session already has 4 children whose `state` is `working` or `needs_input`; children kept open after their turn (`idle` or `unread`) don't count |
  | 10 sessions building at once (Xcode, Swift, Rust) across every session on the Mac, other families included, with 20 GB free (Alex, 2026-12-22) | the child builds, and 10 others build or `df -h ~` shows under 20 GB |

- The fifth limit, 6 subagents at once per session, is about subagents, not sessions; step 6 uses one, so count it.
- **CI, Alex's reviews and the disk are the bottleneck,** not the number of sessions.
- **If a start breaks a limit, stop.** Say which limit, with the count, and ask your parent (the director asks Alex). Start nothing and propose nothing.
- **Check usage** (`get_usage`). When the 5-hour or weekly limit is close, start nothing and tell Alex.

## 2. Check the facts today
A child knows only its brief, so the brief is written from facts checked now, never from memory:
- `git fetch origin`, then the base's head: `git log -1 --oneline origin/<base>`. An architect's or engineer's brief names its base on a `Base: origin/<branch>` line, and a reviewer's or verifier's names its SHA on an `At: <full sha>` line; check that branch or SHA exists like any other;
- `git worktree list`, and `git -C <worktree> status -sb` for any worktree the child continues: uncommitted or unpushed work, and how far behind its base it is;
- the PR and its CI, if there is one: `gh pr view <N>` and `gh pr checks <N>`;
- the free disk, for a child that builds.

## 3. Title it
`<Role> · <keyword>`, with the child's role (Manager, Engineer, Architect, Reviewer, Verifier or Researcher; Director is the root's alone) and a keyword or two: `Engineer · Moves`, `Reviewer · Conventions`. No issue number, effort letter or branch. The title must not match a live session in the family.

## 4. Find or open the tracking issue
Every child has one, opened or found before it starts. In Forge repos, use the `track-work` skill and `~/Development/forge/tools/github/track.py` (a plain command, typed with `~/`, which the kit's exclusions run outside the sandbox, since it calls `gh`). A child that works under its parent's issue says so in its brief.

## 5. Write the brief
- Copy the role's template and fill in every `{{…}}` from steps 2–4 and the plan. Leave out a line that doesn't apply rather than writing "n/a". Check that no `{{` is left.
- **What every brief does** (the templates carry it):
  - opens with **Your role**: the role, its parent, and what's in and out of its lane;
  - **leads with the outcome:** the goal, the checks that prove it (the acceptance criteria, each with its command or evidence: commands with their output, screenshots), and the references to follow; done means every box is ticked or named as not done;
  - gives the child's `/goal` line, the same text as its issue's "Done when" (`~/Development/forge/tools/github/track.py goal <ref>` prints it), with any wait it may stop on ("While waiting", below);
  - names the interfaces and invariants it must keep, and what it must not change;
  - gives the repo, worktree path, branch, PR and tracking issue;
  - says what's already written, and anything uncommitted or unpushed that the child inherits;
  - says what to read first: the repo's CLAUDE.md, the plan, the decisions, the issue and the PR;
  - **points at its sub-plan** in forge `docs/plans/` (Alex, 2026-12-15), where the steps, files and checks are written out, and restates the wave's mantra and its don'ts;
  - lists steps only where their order or safety matters (branches, pushes, kit files, the printer, anything shared); elsewhere the outcome and its checks are enough. It says how to run the tests here: builds and tests as plain commands in the background (`sandbox-and-commands.md`), the Terminal tab only when one can't run that way; the snapshot pictures and the browser tools for UI, and for interactive UI work while Alex is present, Xcode's tools (`sandbox-and-commands.md`, "The Xcode lane");
  - names the folders the child owns, the CI budget, and what goes through its parent;
  - never hands a child a step on forge `docs/guides/working-with-claude.md`, "Ask Alex first", even one he approved: give him the command, or take the step in the session where he said yes;
  - says **what stops it:** the fix-round cap (3), and a time or step budget where one makes sense; past it, the child reports and stops;
  - says how to finish: a self-review of its diff (the `code-review` skill at medium) with what it finds fixed; the repo's `./scripts/check.sh` passing (`check-before-stop` runs it too); the report on its issue and the PR body; and a short message to its parent ("How children report", below). A reviewer, verifier or researcher changes no files, so its brief skips the self-review, `check.sh` and the PR body, and keeps the report;
- **Its working folder is its own worktree** (`cwd`, or its own worktree at start), so it never needs `cd` into another repo or worktree. **A brief never asks a child to work in a second worktree or repo.** That work gets its own session: Terminal-panel commands run outside the sandbox and ask Alex every time.
- **Snapshot tests** (Alex, 2026-12-15):
  - A change re-records and confirms only the snapshots it touches. The Gallery filters with `GALLERY_SNAPSHOT_ONLY`; the app's suites use `-only-testing`. In forge-ios, CI runs the full matrix once when a PR into `main` becomes ready, and weekly on `main`; a push after that re-runs it by dispatch (`ci.md`, forge D-70). Never run it twice locally.
  - Skipping snapshot runs needs Alex's explicit OK, asked through the director with the PR and why. With his OK, the PR gets the `skip-snapshots` label, and that run takes the `Unit` plan instead of the full one. The PR body says what was skipped.
- **Save it with the Write tool, never the shell,** to `docs/briefs/<role>-<keyword>.md` in your own folder, whatever repo it is: your worktree's root, or the main checkout you run in (Alex, 2026-12-17: "why not have all sessions just use docs/briefs for whatever repo they're in?"). Alex's global git ignore (`~/.config/git/ignore`) lists the folder, so git ignores `<folder>/docs/briefs/` in every repo and a brief is never committed. Write only in your own folder; the child reads the brief from there by its full path.
- **A brief lasts as long as your folder.** It's there for a full refresh or a replacement session while you run; the tracking issue keeps the summary after your worktree goes. Briefs already in `~/.claude/briefs/` stay there until the sessions reading them finish.

## 6. Check it as the child would
The child can't ask what a brief meant, so test that it doesn't need to. Give a subagent (the `researcher` agent) only the brief's path, and ask it to read the brief as the child, unable to ask anything, and to list:
- each step it couldn't start without asking;
- each path, branch, SHA, session id or command it can't find or run as written;
- anything that contradicts itself, the plan or the rules.

Fix the brief and save it again. Repeat until the list is empty, or put what's left in the brief as an open question.

## 7. Pick the model, effort and mode
The defaults per role (Alex, 2026-12-16):

| Role | `model` | `effort` |
|---|---|---|
| Manager | leave it out (the parent's own) | as Alex set for the wave, in his words or the director's plan; if neither says, leave it out (the parent's own) |
| Engineer | leave it out when you run on the default (Opus); otherwise the Opus id | `medium`; `high` for risky work: concurrency, file writes, printer control, security |
| Reviewer | as for an engineer | `medium`; `high` for a gate or a release |
| Architect | leave it out when you run on the default (Opus); otherwise the Opus id | `high` |
| Verifier, Researcher | as for an engineer (no Sonnet model is enabled on Alex's account, 2026-12-19) | `medium` |

- Max only when Alex asks. To change a running child's model or effort, use `set_session_model` and `set_session_effort`.
- **Read-only or mechanical work** (surveys, audits, link and docs checks) shares the checkout. Two exceptions get their own worktree (step 8): a verifier, which builds and checks out branches, and an architect, which writes its plan on a branch of its own.
- **Permission mode:** a child runs in its parent's exact mode (Alex, 2026-12-15); never raise it. Messages arrive in any mode, plan mode included (Alex set `crossSessionInbound` to `accept` on 2026-12-17); a busy session reads one only when its current work finishes. Plan mode is the one exception, for a child whose approach Alex should approve before it builds.
- **Refusals carry over:** never ask a child to do what was refused to you or Alex. Steps only Alex takes stay with Alex in every mode.

## 8. Start it, or propose a card
**Only on a turn Alex began** (his own message, not a side-sessions event or another session's message), start it with `start_session`:
- `initiation`: `"user_asked"`; `context`: `"fresh"`; `title`: the title; `name`: a short slug of it;
- `prompt`: "Your brief is `<your folder>/docs/briefs/<file>`. Read it first with the Read tool, then do what it says.", with your folder written out as its full path, plus the start SHA and anything that changed since you wrote it;
- `background`: the effort in two sentences, the parent's name and id, and the issue;
- `model` and `effort` from step 7;
- `use_worktree`: `true` for a manager, an engineer, an architect and a verifier; a reviewer and a researcher share the checkout (`false`), and a reviewer reads at its SHA there without switching;
- `wake_when_done`: `true`.

Then check the title with `get_session` and fix it with `set_session_title` if it differs. Rename it when its task changes.

**On any other turn the app refuses a start.** Propose it instead with `start_session` and `initiation: "own_initiative"`, with the same title, name, prompt, background, model, effort and `use_worktree`, and without `wake_when_done`, which a card doesn't take. Say plainly that a card is waiting for Alex to start it, and tell your parent.

## 9. Tell the director
- A manager tells the director with `SendMessage`: the title, the session id, the brief's path and the issue.
- Note the start on the issue (`~/Development/forge/tools/github/track.py note …`). The director keeps the umbrella issue current; a manager keeps its effort's issue current.
- Then do other work. The app wakes you when the child's turn ends; run `child-handback` then.

## While waiting
- **A parent waiting** on children, subagents or Alex ends its turn with one status line, saying what it waits on, and acts when it's woken. It never spends turns checking.
- **A `/goal` and a wait:** an effort that will wait gets no `/goal`, or a `/goal` whose done-when names that wait as a valid stop ("stopping is allowed when the next step waits on <who>, and the last message says so in one line"). A goal that can't stop on a wait re-fires every turn until it's met.

## The director and managers
**The director** has no brief, because Alex directs it.
- **One per product family,** titled `<repo or product> · Director`, for example `Thingforge · Director`. It works from the main checkout Alex started it in, and that checkout stays on `main`.
- **What it works from:** the rules, Alex's words, the plans and decisions, its memory, and the umbrella issue, where it keeps its standing state.
- **Its job:** it plans with Alex and splits the work into efforts; hands an effort with more than about three children to a manager; briefs managers and engineers, and grants build slots across efforts; reviews and merges, keeps the tracking current, and reports to Alex.
- **It takes the small cross-cutting pieces a child can't:** a branch or PR in another repo that the child needs; plan and decision updates; tracking; clean-up.
- **It delegates tasks, not judgment.** Architecture, scope and the plan stay with the director and Alex. A child that finds the plan wrong stops and asks; it doesn't redesign on its own.
- **It decides small things itself:** anything reversible and covered by the docs and decisions, noted where it's decided (a Ruling line). Real decisions go to Alex in one short list, each with a recommendation: design picks, and the Ask Alex items in each repo's CLAUDE.md.
- **It never builds features or does a child's work.** It waits for children instead.
- **It doesn't poll or hover.** It starts children with `wake_when_done`, does other coordination meanwhile, and acts when a child's turn ends or it sends a message.
- **Its sessions start on Alex's turns only.** On any other turn it proposes a card.
- **Who starts whose children:** a manager starts its own children: by a card (`start_session`, `own_initiative`) or on Alex's word in its session. The director starts only managers and its own direct children. Interactive UI work is a manager's to start too, since it drives the Simulator through Xcode's tools; the director keeps starting the unattended verifiers that need the Simulator tool, which is fixed when a session starts.
- **It keeps its context lean.** It delegates reading big diffs and logs to subagents or the child, and keeps the plan and state in files and issues, not in the conversation. When the context gets large (`get_usage`), it writes the state into the umbrella issue (each child, its branch and PR, the decisions pending) and asks Alex to start a fresh director from it.
- **At kickoff** it runs `./tools/claude/install.sh --check` in forge, and tells Alex to run the install if anything differs.

**A manager** does the same for one effort, below the director: it plans, briefs, starts and merges its children, keeps its effort's issue current and reports to the director.

**Instructions are Alex's.** Children never edit CLAUDE.md, AGENTS.md or the rules. They propose a change in their report; the director vets it, and Alex approves anything user-level.

## Splitting the work
Any role may split its work (`coordinating-sessions.md`, "Splitting the work"); a parent keeps these rules for its helpers:
- **Each piece** gets its own files, its own brief and a way to check it. Never split what is built or tested together.
- **The parent checks** its helpers' results before reporting up.
- **Helpers inherit** the rules and the parent's limits. A sub-session is titled by the naming rule (step 3). Helper scripts follow `sandbox-and-commands.md`: in the worktree's `scripts/`, run as `./scripts/<name>.sh`, throwaway ones deleted before committing.
- **A sub-session starts only on a turn the user began;** otherwise propose a card (step 8).

## Who owns what
- **One session per repo.** A session writes only in its own repo and reads the others by path. A change across repos is one session and one linked PR per repo, coordinated by their parent.
- **One writer per set of files.** Every brief names the folders its child owns. Sessions that touch the same files run one after another. Work in other repos or new packages runs alongside them.
- **Index rows and changelogs are the parent's:** a child never edits `docs/plans/README.md`, `docs/README.md` or a changelog. Its report gives the row or the changelog line, and the parent adds it when it merges.
- **Related parallel sessions talk directly** (Alex, 2026-12-16), not through a relay session. Their parent gives them a narrow rule in their briefs: what to tell each other and when (a shared interface changed, a file to stay out of, a finding the other must act on). Each such message copies the parent.
- **A UI wave has a conventions lead** (Alex, 2026-12-16): a pinned `Reviewer` session that reviews every UI PR before it merges. The director merges only on its "ok", at the SHA it checked. Its must-fixes go back to the PR's session; its notes don't block. The director and managers ask it the convention questions, and children may too, copying their parent.
- **Merging on reviews:** every reviewer leaves exactly one review entry on the PR at the commit it reviewed, `Approved at <full SHA>. …` or `Changes requested at <full SHA>: 1. …`, posted with `gh pr review N --comment` (a reviewer agent returns the line, and its parent posts it). Before merging, run `gh pr view N --json reviews,headRefOid`, and merge only when each named reviewer's latest entry starts `Approved at` and names the current `headRefOid`. A new push voids every earlier entry. Never `--approve` or `--request-changes`: PRs are opened from Alex's account, and GitHub rejects an author's own approval.
- **The disk:** `guard-bash` refuses builds under 20 GB free, and `session-start` warns under 25 GB. Then the director archives merged worktrees: each child removes its own with `finish-worktree.sh`, sandbox off (`worktrees-branches-prs.md`, "A session cleans up after itself"). A removed worktree leaves its DerivedData folder behind (on 2026-12-17, about 23 GB for ten forge-ios worktrees), so the director's sweep also deletes the DerivedData folders whose `info.plist` `WorkspacePath` names a worktree that's gone, their Rust `target/` folders, and the empty `.claude/.cc-writes` folder a self-removal leaves. Children never delete things to make room; they tell their parent.

## Refresh points: new settings and rules
- **Settings reload by themselves.** Claude Code watches the settings files, so permission, sandbox and hook changes reach running sessions without a pause. Model and effort are the exception (step 7).
- **CLAUDE.md and the rules load when a conversation starts.** A running child picks them up at a refresh point.
- **A refresh point is the end of a step:** its work committed and pushed, nothing half-done. Every brief names them. A child checks for a refresh request at each one before it starts the next step.
- **A light refresh is the usual one.** The parent names the files that changed. At its next refresh point, the child re-reads them, says in one line what changes for it, and carries on.
- **A full refresh** is for a child whose context is large, or whose work keeps drifting from the rules:
  1. The child writes a hand-off note on its issue: what's done, the next step, the decisions it made (its Ruling lines), open questions, and the commit it pushed. It tells its parent and ends its turn.
  2. The parent clears the session (`clear_session`). The child keeps its row, name, worktree and mode.
  3. The parent sends the brief again from `<its folder>/docs/briefs/`, with "continue from the hand-off note on #N".

## How children report
Every template asks for these, and `child-handback` checks them.
- **A status word first,** in a message under 15 lines that links the full report (on the issue, the PR or a notes file) rather than pasting it:

  | Status | Means |
  |---|---|
  | `DONE` | Every box is ticked, and the checks pass |
  | `DONE_WITH_CONCERNS` | Done, with doubts the parent should read first, listed right after the status. From a reviewer, notes or must-fixes; from a verifier, checks that failed or weren't run |
  | `BLOCKED` | Can't go on: what blocks it, and what would unblock it |
  | `NEEDS_CONTEXT` | A question the brief doesn't answer, with the child's best guess |

- **Full links:** each issue, PR, release, run and commit is written as its full GitHub URL (`https://github.com/h3ckman/<repo>/issues/<n>`) in anything meant for Alex, never a bare `#N`.
- **Ruling lines:** when a child decides something its brief left open, it writes `Ruling: what — why — cost if wrong` on the issue, and lists every Ruling again in its final report. A parent writes its own the same way.
- **At most 3 fix rounds** from a parent to one child. After the third, the parent rules on what's left (a Ruling line), takes it to its own parent, or replaces the child (`child-handback`, step 6).
- **A verifier's evidence** counts only from a run it did itself, at the SHA it reports, in the same turn. An earlier run, another session's output or a report is no evidence.

## Messages
Messages reach a session in any permission mode (`crossSessionInbound` is `accept`, Alex, 2026-12-17); a busy one reads them when its current work finishes, and each one to an idle session starts a turn that re-reads its whole context. Parents and children alike:
- **One message per step,** at its end.
- **Instructions travel as files;** a message points to them ("read X at SHA Y").
- **No message to an idle session** unless it must act now. Anything for the record goes on the issue.
- **Copy the parent** only on changes that affect it.
- **No reply chains:** past two exchanges, the parent decides and writes it down.
- **A ruling states the end state** to reach, and that it overrides every earlier message on the subject (forge#202: a ruling and its reversal crossed on SlicerKit#89).
- **Archive finished sessions promptly,** each by its own parent: a manager's children once the director (or Alex, where he directs the manager) says those named sessions may go; the director's direct children on Alex's yes. An archived session receives nothing.

## Dry run
`/start-child --dry-run <role> <keyword>` does steps 1, 3, 5 and 7 and starts nothing:
- it skips `get_usage` in step 1 and the subagent in step 6, since nothing will run;
- the brief goes to `$TMPDIR/start-child/<role>-<keyword>.md` (Write tool), with made-up facts marked as samples;
- it prints the title, model, effort and the `start_session` call it would make; where the model picker isn't at hand, it prints the alias (`opus`) in place of the Opus id;
- it opens no issue and sends no message.

To test the limits, a dry run may take pretend counts in place of the live ones: `--sessions <n>` (live in the family), `--level <n>` (this session's levels below the director), `--children <n>` (this session's live children) and `--idle <n>` (how many of them are idle or unread). Step 1 then:
- stops with `--sessions 15`, or with `--level 3`, and names the limit;
- stops with `--children 4 --idle 0`: 4 children working;
- goes on with `--children 4 --idle 2`: only 2 are working.
