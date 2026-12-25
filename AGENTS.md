# Agent guide: Sampo3D

Sampo3D is the shared 3D core for Thingforge and its libraries (forge D-52, D-55): one camera, one input layer (touch, Pencil, trackpad, mouse, keyboard), hit-testing and renderer protocols, overlays, and one wgpu renderer that draws models, the bed and G-code as layers (forge D-56). Swift and SwiftUI, with the Rust readers, renderer, geometry core and generators in `rust/`; MPL-2.0. This file is the start for every agent, and for people too. The plan and decisions for every Forge repo live in [forge](https://github.com/h3ckman/forge) (its `docs/`, decisions `D-nn`); clone it beside this repo as `../forge`. Read it by path; changes there run in a session there.

## Start here
1. **Start with the kickoff steps** in `../forge/.claude/skills/kickoff/SKILL.md` (in Claude Code, `/kickoff`): read the docs, check them against this machine, and write your reading, plan and doubts before changing anything. The order of work across repos: forge `docs/guides/working-with-claude.md`.
2. This file, then [`CONVENTIONS.md`](CONVENTIONS.md): the repo's rules (`CONV-n`).
3. The doc rules: forge's [shared ones](https://github.com/h3ckman/forge/blob/main/docs/conventions/docs.md).
4. The map of the docs, [`docs/README.md`](docs/README.md), then [`docs/plans/first-version.md`](docs/plans/first-version.md), [`docs/decisions.md`](docs/decisions.md) and forge `docs/decisions/D-52-one-shared-3d-viewport.md`.
5. Your task's issue, and its plan in this repo's `docs/plans/` or forge's.

## Hard rules
One line each; the rule itself is in `CONVENTIONS.md`.
- **Scope:** reading, making, fixing and showing 3D (forge D-55): the viewport, the readers, the geometry core and its generators, named for the Sampo, the mill of Finnish myth that the smith Ilmarinen forged and that makes things; never slicing, G-code reading or app features, and no dependency on SlicerKit (`CONV-1`).
- **Ask Alex first** before shipping an app to the public; library releases are routine (`CONV-11`).
- **Never weaken a check.** `scripts/check.sh` and `.githooks/` come from forge; fix what they report.
- **Session rules are forge's kit** (forge D-66): this repo's `.agents/rules/`, written by a kit release; read the ones that apply before you act (Claude Code loads them through `.claude/rules/` links). Track work with the `track-work` skill and forge's `tools/github/track.py`.
- **Nothing secret in git** (`CONV-7`).
- **Licenses:** an SPDX line first in every source file; Apple frameworks only unless a decision says otherwise; check against forge D-23 (`CONV-6`).
- **No Claude attribution** in commits or pull requests (`CONV-9`).
- **Test-first** for camera maths and gesture rules (`CONV-5`); the spec's test vectors are the contract for other implementations (`CONV-4`).
- **Accessibility is part of done** (`CONV-14`).

## Where things live
| What | Where |
|---|---|
| The repo's rules | [`CONVENTIONS.md`](CONVENTIONS.md) |
| Interaction rules, camera numbers, the G-code move buffer | [`docs/spec.md`](docs/spec.md), vectors in `spec/` |
| Decisions (`VK-n`) | [`docs/decisions.md`](docs/decisions.md) |
| What's next, plans | [`docs/roadmap.md`](docs/roadmap.md), [`docs/plans/`](docs/plans/first-version.md) |
| Swift products | `Sources/` (`Sampo3D`, `Sampo3DFormats`, `Sampo3DRealityKit`, `Sampo3DRender`, `Sampo3DWGPU`, `Sampo3DField`, `Sampo3DGeometry`, `Sampo3DLicenses`) |
| Rust readers, renderer, geometry core and generators | `rust/crates/` (forge D-53, D-56, D-61) |
| Tests, sample app | `Tests/`, `Examples/ViewingModels` |
| Forge's decisions, doc templates | forge `docs/decisions/`, forge `docs/templates/` |

## Build
```bash
swift build
```
The Rust library `Sampo3DFFI.xcframework` (readers, renderer, geometry core and generators, VK-14) comes from the release named in `rust/ffi.lock.json`; `scripts/build-ffi.sh` builds it locally.

- **Builds:** `swift`, `xcodebuild` and `cargo` as plain commands, pointed at paths and run from your own worktree (`sandbox-and-commands.md`), such as `cargo test --manifest-path <path>/rust/Cargo.toml`.
- **Skills** (`.claude/skills/<name>/SKILL.md`, step lists any agent can follow): the kit's `track-work` (with forge's `tools/github/track.py`), `start-child`, `child-handback`, `merge-slice`, `docs-lookup`, `kit-release` and `debugging`.

## Test
```bash
swift test
./scripts/check.sh
```

## Done means
`CONV-14` in `CONVENTIONS.md`, and `scripts/check.sh` passing.
