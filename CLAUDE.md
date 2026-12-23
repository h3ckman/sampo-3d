# CLAUDE.md

@AGENTS.md

## Claude Code only
- **Start with `/kickoff`** from forge (`../forge/.claude/skills/kickoff/SKILL.md`): read the docs, check them against this machine, and write your reading, plan and doubts in plan mode before changing anything. The order of work across repos: forge `docs/guides/working-with-claude.md`.
- **Session rules are forge's kit:** this repo's `.claude/rules/`, written by a kit release (forge D-66). Track work with the `track-work` skill and forge's `tools/github/track.py`.
- **Builds:** `swift`, `xcodebuild` and `cargo` as plain commands, pointed at paths and run from your own worktree (`sandbox-and-commands.md`), such as `cargo test --manifest-path <path>/rust/Cargo.toml`.
- **Skills:** the kit's (`track-work`, `start-child`, `child-handback`, `merge-slice`, `docs-lookup`, `kit-release`).
