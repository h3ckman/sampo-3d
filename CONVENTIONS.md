# Conventions

The rules for Sampo3D, for people and agents. [`AGENTS.md`](AGENTS.md) is the front door; this page holds the repo's rules. One rule, one place: where another page owns a rule, the line here links it. Cite these as `CONV-n`. Numbers never change: a retired rule keeps its number and says so, and a new rule takes the next number. Each rule ends with the check that covers it; "Review" means a person looks in the PR.

## The rulebooks

| Rulebook | Prefix | Covers |
|---|---|---|
| [`docs/conventions/rust.md`](docs/conventions/rust.md) | `RUST` | Every Rust change in `rust/crates/`: references, tools, docs, errors, `unsafe` |

The other rules are on this page. The doc rules are forge's [shared ones](https://github.com/h3ckman/forge/blob/main/docs/conventions/docs.md) (`DOC`). Another repo's rules are cited with its name first: "forge DOC-n", as with "forge D-46" (forge DOC-16).

## Scope and shape

### 1. What belongs here
Reading, making, fixing and showing 3D (forge D-55): one camera, one input layer, hit-testing and renderer protocols, overlays, and one wgpu renderer whose layers draw models, the bed and G-code from the move buffer in [`docs/spec.md`](docs/spec.md) (forge D-52, D-56); the file readers; and the geometry core, which makes and fixes meshes, with the generators built on it. Model editing tools may live here too. Slicing, reading or checking G-code, and app features never do, and nothing here depends on SlicerKit.
**Check:** Review.

### 2. Shaped like an Apple framework
SlicerKit's [kit rules](https://github.com/h3ckman/SlicerKit/blob/main/docs/conventions/kit.md) (`KIT-n`) apply: Swift API design guidelines, DocC, `Sendable`, value types for state, no singletons.
**Check:** Review; DocC builds without warnings.

### 3. Apple first
Use the platform's own gestures, materials and accessibility; write our own only where they can't keep the rules (Z-up, fitted home view, Pencil plus fingers, identical behavior across renderers), and record why in [`docs/decisions.md`](docs/decisions.md).
**Check:** Review.

### 4. Same rules on Android later
The gesture rules and camera numbers are a spec with test vectors ([`docs/spec.md`](docs/spec.md)), so a Kotlin implementation can match them exactly. Change the spec and its vectors with the Swift reference.
**Check:** the spec's test vectors in `swift test`.

### 5. Test-first for camera maths and gesture rules
They're pure logic and run on Linux in CI: write the test first.
**Check:** `swift test` on Linux in CI.

## Licensing and hygiene

### 6. SPDX lines and licenses
MPL-2.0; every source file starts with its SPDX line. Dependencies are Apple frameworks and the permissive Rust crates listed in [`rust/NOTICE.md`](rust/NOTICE.md), checked against forge D-23 (forge D-55); any other needs a decision. Check every new dependency, snippet or asset against forge D-23 before it lands.
**Check:** Review.

### 7. No secrets or personal details
Never commit keys, signing identity or personal network details.
**Check:** `scripts/check.sh` (gitleaks).

### 8. Comments say how it is and why, or nothing
No history or plans in code; those go in commits, issues, plans and decisions.
**Check:** Review.

### 9. No Claude attribution
No `Co-Authored-By: Claude` or similar lines in commits or pull requests.
**Check:** Review.

### 10. Developer Certificate of Origin
Contributions are MPL-2.0; sign off every commit under the [DCO](https://developercertificate.org) (`git commit -s`). Open an issue before large changes; keep pull requests focused.
**Check:** Review.

## Ask first

### 11. Releases are routine; apps are Alex's
Sampo3D releases and their binaries are routine library releases: publish them without asking once their tests pass (Alex, 2026-12-11), with the **Release** workflow on `main` (`gh workflow run release.yml -f version=X.Y.Z`; `dry_run=true` checks a change to that path without publishing). It builds the one XCFramework, `Sampo3DFFI` (VK-14), with `scripts/release-binaries.sh`, commits its lock file, `rust/ffi.lock.json`, and publishes one release with the zip and `SHA256SUMS`. Ask Alex before anything that ships an app to the public (App Store, TestFlight, Google Play, announcements).
**Check:** Review.

## Git, issues and pull requests

### 12. Forge's rules for the work
Issues, branches, pull requests, release notes and docs passes follow forge's session rules, forge D-37 ([github.md](https://github.com/h3ckman/forge/blob/main/docs/guides/github.md)), forge D-46 and forge D-57 ([releases.md](https://github.com/h3ckman/forge/blob/main/docs/guides/releases.md)): an issue per chunk of work, opened with forge's `tools/github/track.py`; `feat/`, `fix/`, `docs/`, `chore/` branches; squash merges titled with the PR title; a `release-note` block in every PR; no session log; a docs pass at the end of every session.
**Check:** the `release-note / check` job; Review.

### 13. Required checks
The ruleset on `main` requires `release-note / check`. The docs check runs on every PR and before every commit (`.githooks/pre-commit`; turn it on once per checkout with `git config core.hooksPath .githooks`; it needs forge cloned beside this repo): broken links and merge markers block; read its warnings and fix what applies. CI has four workflow files (forge D-70), and a new job goes into one of them: `ci.yml` runs every Linux check on pull requests and pushes to `main`; `apple.yml` holds every Mac job, run on dispatch (`gh workflow run apple.yml --ref <branch>`), by `weekly.yml` on `main` each Monday and inside `release.yml`, never on a pull request or push.
**Check:** the ruleset on `main`; `scripts/check.sh`.

## Done

### 14. Definition of done
`swift build` and `swift test` pass on macOS and Linux (logic) and the iOS Simulator (UI); DocC builds without warnings; previews at every size class; docs updated. Accessibility is part of done: VoiceOver descriptions of the view, keyboard control, Reduce Motion (no inertia animations), large text for overlays.
**Check:** `scripts/check.sh`; the PR's checks.
