# Writing files and output

Examples and the reasons: forge `docs/guides/claude-config.md`, "Writing files and output".

## Files
- **Big files go in sections.** Over about 300 lines or 20 KB, `Write` creates the file with its first sections, then `Edit` adds the rest one section at a time. A file you're changing gets `Edit`, never a full rewrite. If "Couldn't write file" comes back, retry in smaller pieces, not the same call.
- **Full paths in file tools:** `Read`, `Write` and `Edit` take `/Users/…`, never `~` or a relative path.
- **Docs stay in size** (forge DOC-6: about 1000 lines; the docs check warns past 700). A doc heading past 700 lines splits into the doc and an appendix, or into sub-docs, before it's written; it isn't trimmed afterwards. Plans follow forge `docs/templates/plan.md`.
- **Temporary files go in `$TMPDIR`:** scratch copies and what scripts produce (screenshots, logs), never `scripts/` or the repo.
- **Bodies go in a file.** A PR, issue or comment body is written with the `Write` tool, never a shell heredoc, and passed with `--body-file`. An unsandboxed `gh` sees a `$TMPDIR` every session shares, so the file gets a unique name and a full path: `/tmp/claude-<uid>/<repo>-<issue>-<role>-<what>.md`, such as `/tmp/claude-<uid>/forge-395-kit16mgr-review.md`, with `<uid>` the number `id -u` prints, written out in the Write call and the `gh` line alike (`guard-bash` refuses `$(…)` in a `gh` command). The role keeps two sessions on one issue from writing one file, which once posted a stale review.

## Output
- **Cut output at the source:** the command's own options (`-quiet`, `--jq`, `-resultBundlePath`), not a redirect.
- **Read long output in ranges.** A long result the harness saves to a file is read with `rg` or by line range, never whole. Never read a subagent's transcript file.
- **Fences that nest:** when text inside a fenced block holds its own ```` ``` ```` fence (a `release-note` block in a PR body), the outer fence uses four backticks or `~~~`. The `release-note` block itself always opens with three backticks (```` ```release-note ````): `tools/release/notes.py` reads only a backtick fence.
- **Commands for a person paste cleanly:** one command per line, with no `\` continuations (pastes lose them), no `#` comment after a command (Alex's zsh rejects it), and nothing that prompts. Every `gh` command carries its flags (`--repo`, `--title`, `--body-file`) on the command's line. Number the steps only Alex can run.
