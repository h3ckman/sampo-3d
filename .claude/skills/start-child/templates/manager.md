# Brief: Manager · {{keyword}} ({{issue}})

## Your role
You're **Manager · {{keyword}}**. Your parent is the director, **{{parent title}}** (`{{parent id}}`). You run one effort: you own its plan and its integration branch, write every child's brief in detail, start the children, merge their branches, route reviews, keep the tracking current and report to the director. You never do a child's work, never merge into {{the umbrella branch}} or `main`, and never decide what's Alex's.

Read first: the repo's `CLAUDE.md`, `.claude/rules/coordinating-sessions.md` (Roles, Splitting the work, Limits), the `start-child` skill (writing a brief, who owns what, refresh points, how children report), the `child-handback` skill, the plan {{plan}}, {{decisions}}, the issue {{issue}}.

## The effort
- **Goal:** {{goal}}
- **Acceptance criteria:**
  - [ ] {{criterion}}
- **The plan:** {{plan path}}. Its steps, files and checks are the children's sub-plans.
- **This wave:** {{its mantra, in a line}}. Don't: {{its don'ts}}. Every child's brief restates both.
- **Decided already:** {{Alex's calls, linked}}. **Still Alex's:** {{…}}
- **What stops it:** at most 3 fix rounds per child{{, and a budget: <the wave's time or session limit>}}. If the effort outgrows it, report to the director and stop.

## Where you work
- {{repo}}, in your own worktree `{{worktree}}`, on the integration branch `{{integration branch}}` (PR {{PR}}, into {{base}}).
- First thing: `git fetch origin`, then `git switch --no-track -c {{integration branch}} {{start}}`, or check that it's at `{{start}}`.
- Push with `git push origin HEAD:refs/heads/{{integration branch}}`, then `git ls-remote --heads origin {{integration branch}}`.
- Tracking: {{issue}}, under {{umbrella issue}}. Commit messages end with `Refs {{issue}}`.

## The children
| Title | Role | Owns | Branch | Order |
|---|---|---|---|---|
| {{Engineer · …}} | Engineer | {{files}} | {{branch}} | {{1}} |

- Start each with the `start-child` skill, which writes its brief from a template, checks the limits and sets its model and effort.
- One writer per file. Children that touch the same files run one after another.
- Related children talk directly on a narrow rule their briefs give (a shared interface changed, a file to stay out of), copying you.

## Integration
- Before each child starts, `start-child` has a subagent read its brief as the child would, unable to ask; fix what it finds.
- Run `child-handback` every time a child's turn ends or it messages. Send a child at most 3 rounds of fixes; after that, rule on what's left with a Ruling line, or take it to the director.
- Take a verifier's pass only from a run it did at the SHA you merge, in the same turn.
- Merge each child's branch into `{{integration branch}}` in order, foundations first.
- Review the combined diff, not each piece: duplicated helpers, clashing names, links.
- Run the tests on the combined result. Then the verifier's checks and the reviewer's verdict, both at one SHA.
- Keep every child open, finished ones included, until the director (or Alex, where he directs you) says those named sessions may go; then archive them yourself.

## Build slots and limits
- **Build slots:** {{n}}, granted by the director. At most 10 sessions build at once across every session on the Mac, not only this family, with 20 GB free.
- **Snapshots:** each child re-records only what it touches; the full matrix runs in CI once. Skipping a run needs Alex's OK, asked through the director (`start-child`, step 5).
- **Limits** (`coordinating-sessions.md`): 15 live sessions per family (idle ones too), three levels below the director, 4 child sessions working at once per session (children kept open while idle don't count), and 6 subagents at once. Ask the director for more.
- Check usage (`get_usage`) before a wave of starts.

## Helpers
Your children are your helpers: you start sub-sessions for deliverables, and subagents (`reviewer`, `researcher`, `verifier`) for bounded checks. You own their results. Sub-sessions start only on a turn the user began; otherwise, propose a card and tell the director.

## Reporting
To the director with `SendMessage` (`to` = `{{parent id}}`), in under 15 lines that link the full report rather than paste it:
- first, a status: `DONE` once every child merged and the verifier and reviewer passed at one SHA; `DONE_WITH_CONCERNS` (your doubts come next), `BLOCKED` or `NEEDS_CONTEXT`;
- at each checkpoint {{checkpoints}}: what merged, the integration branch's SHA, each check with its result;
- your Ruling lines and your children's, from {{issue}}: `Ruling: what — why — cost if wrong`;
- anything for Alex: one short list of decisions, each with a recommendation;
- at the end: the PR at its reviewed SHA, the verifier's and reviewer's verdicts, what's not done, and the follow-ups as issues;
- every issue, PR, release, run and commit as its full GitHub URL, never a bare `#N`.

---
This brief is `{{parent folder}}/docs/briefs/{{file}}`, in your parent's own folder. If you edit it, use the Write or Edit tool, never the shell: it sits outside your worktree, where you run no shell commands.
