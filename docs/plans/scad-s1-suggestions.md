# Suggestions beside the SCAD S1 plan ([h3ckman/sampo-3d#44](https://github.com/h3ckman/sampo-3d/issues/44); effort [#38](https://github.com/h3ckman/sampo-3d/issues/38))

**Status:** decided (2026-12-19) · **Updated:** 2026-12-21

Proposals from the architect who wrote [`scad-s1.md`](scad-s1.md). Each item's first line gives its outcome:
- **Alex** decided scope, direction, license matters, the umbrella plan and the rulebook (2026-12-19);
- **the manager** decided the small, reversible items inside the effort.

Accepted rule texts go into [`../conventions/rust.md`](../conventions/rust.md) as they are, in Step 0's P0.1. Each is at most three lines, then a `**Check:**` line (forge DOC-13).

## 1. The rulebook
### 1.1 Prefer `#[expect]` to `#[allow]`, so stale exceptions fail
**Accepted (Alex, 2026-12-19).**
- **What:** RUST-3's allow becomes an expect. #40's crate-level exceptions become `#![expect(…, reason = "sampo3d#40: …")]`.
- **Why:** Rust 1.81's `#[expect]` warns when its lint no longer fires ([1.81 notes](https://blog.rust-lang.org/2024/09/05/Rust-1.81.0/)), and `-D warnings` makes that an error. So the ratchet enforces itself.
- **Rule text (replaces RUST-3):**
  > ### 3. Clippy finds nothing
  > Run `cargo clippy --workspace --all-targets --locked -- -D warnings`. Silence a lint only on one item, with `#[expect(lint, reason = "…")]`; a crate-wide `#![expect]` is for a tracked cleanup and names its issue.
  > **Check:** the same command (CI); `clippy::allow_attributes` and `clippy::allow_attributes_without_reason` are denied.
- **Config:** `allow_attributes = "deny"` and `allow_attributes_without_reason = "deny"` in `[workspace.lints.clippy]`.

### 1.2 Put the official docs first in the references
**Accepted (Alex, 2026-12-19).**
- **What:** a first row: "The Rust Style Guide, Cargo, Clippy, rustdoc and the Nomicon: what they say wins". rust-analyzer's style guide gets the note "for an application: ignore its no-public-API rule".
- **Why:** first-party docs settle disputes (#40's edit 14).

### 1.3 Errors: lowercase, `Send + Sync`, checked by a test
**Accepted (Alex, 2026-12-19).**
- **Why:** C-GOOD-ERR ([interoperability](https://rust-lang.github.io/api-guidelines/interoperability.html)); UniFFI's errors ([UniFFI](https://mozilla.github.io/uniffi-rs/latest/types/errors.html)).
- **Rule text (replaces RUST-5):**
  > ### 5. Libraries return typed errors
  > A library's errors are a `thiserror` enum implementing `std::error::Error`, `Send + Sync + 'static`, with messages lowercase and without a trailing period; never `anyhow` in a library.
  > **Check:** each crate's `errors_are_send_sync` test (a generic `fn check<T: Send + Sync + 'static>()`); Review for the wording.

### 1.4 The lints for RUST-4, RUST-6, RUST-8 and RUST-9
**Accepted (Alex, 2026-12-19).** #40's edits 1 to 6, worded:
> ### 4. Every public item has a doc comment
> Says what it is or does, in its units where that matters; fallible functions have `# Errors`, ones that can panic `# Panics`, `unsafe fn` `# Safety` (C-FAILURE).
> **Check:** `missing_docs`, `clippy::missing_errors_doc`, `missing_panics_doc` (workspace lints); `cargo doc --no-deps` with `-D warnings` (CI).

> ### 6. No `unwrap`, `panic!`, `todo!` or `dbg!` outside tests
> Return an error instead; `expect` only for an invariant the code guarantees, its message stating the invariant.
> **Check:** `clippy::unwrap_used`, `panic`, `todo`, `unimplemented`, `dbg_macro` denied; `rust/clippy.toml` allows them in tests.

> ### 8. `unsafe` only where a crate's job needs it
> `unsafe_code` is denied workspace-wide; a crate holding a C or UniFFI boundary expects it by name, with its reason. Today: the `-ffi` crates and `sampo3d-render`'s `ffi` module.
> **Check:** the `unsafe_code` workspace lint.

> ### 9. Every `unsafe` block says why it's sound
> A `// SAFETY:` comment right above each block names what the caller or the code guarantees.
> **Check:** `clippy::undocumented_unsafe_blocks` denied.

### 1.5 New rules: boundaries, limits, determinism, integers, features, types
**Accepted (Alex, 2026-12-19).** Rule 14 applies to the whole workspace, with no exceptions: existing uses are converted in P0.2.
- **Why:**
  - the Nomicon on unwinding into C ([FFI](https://doc.rust-lang.org/nomicon/ffi.html));
  - WASM panics abort ([wasm32](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html));
  - platform-dependent float precision and HashMap's arbitrary order ([f64](https://doc.rust-lang.org/std/primitive.f64.html), [HashMap](https://doc.rust-lang.org/std/collections/struct.HashMap.html));
  - release doesn't check overflow ([profiles](https://doc.rust-lang.org/cargo/reference/profiles.html));
  - features are additive ([features](https://doc.rust-lang.org/cargo/reference/features.html));
  - C-NEWTYPE;
  - forge `docs/research/dimforge.md` on exposing a math library's types.
- **Rule texts:**
  > ### 12. Nothing unwinds across a C boundary
  > Every `extern "C"` or UniFFI entry point runs its body in `catch_unwind` and returns an error; release keeps `panic = "unwind"`.
  > **Check:** Review; a test per `-ffi` crate that a panicking call returns an error.

  > ### 13. Interpreters stop on limits, not panics
  > Code that runs user input (SCAD, `csg-program`) bounds depth, steps, sizes and memory, and checks a cancel flag; on WASM a panic aborts the host.
  > **Check:** each limit's test; the evaluator fuzz target under small limits (CI).

  > ### 14. Same input, same bits, everywhere
  > No std transcendental math on `f64` or `f32`: SCAD code calls `sampo3d_csg::math`, other code calls `libm`. No hash-map order reaches output (`IndexMap`, `BTreeMap`); no clock in a library's `src/`.
  > **Check:** `disallowed-methods` and `disallowed-types` in `rust/clippy.toml`; CI greps for `libm::` in the SCAD crates outside `sampo3d_csg::math`, and for `Instant` or `SystemTime` in the `src/` of `WASM_CRATES`; the conformance runs on macOS, Linux and WASM.

  > ### 15. Counts and indexes are checked
  > An integer made from input, or from a number, goes through a checked conversion; sizes multiply with `checked_*`.
  > **Check:** `clippy::cast_possible_truncation`, `cast_sign_loss` denied in the SCAD crates and the readers; Review.

  > ### 16. Features only add things
  > A Cargo feature never changes behavior or removes API; a switch for tests is a `--cfg` flag.
  > **Check:** Review; `cargo hack check --each-feature` (CI).

  > ### 17. Named types at crate boundaries
  > A public geometry API takes `Point2`, `Point3`, `Size2`, `Size3` or `Affine3`, not a bare array or another library's type; kernel types stay inside `sampo3d-geometry`.
  > **Check:** Review.

### 1.6 Turn on `unreachable_pub`, measured first
**Accepted (Alex, 2026-12-19).**
- **What:** RUST-11's check becomes `unreachable_pub = "deny"` ([rustc lints](https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html)).
- **Measured first:** P0.2 counts the hits. With more than about 50, the lint starts as a `#![expect]` per existing crate, under #40.

### 1.7 Keep the `restriction` group and `arithmetic_side_effects` off
**Accepted (Alex, 2026-12-19).**
- **Why:** Clippy says never to enable `restriction` whole ([Clippy](https://doc.rust-lang.org/clippy/)), and `arithmetic_side_effects` would flag float arithmetic everywhere. Rule 15's cast lints catch the real hazard.
- **When:** revisit at the W1 retro.

## 2. Lints and CI
### 2.1 `cargo-deny` for licenses and duplicates
**Accepted (Alex, 2026-12-19).** In P0.2:
- a `rust/deny.toml`, whose allow-list comes from reading forge D-23 itself;
- `cargo deny check licenses bans` in `ci.yml`'s `rust` job.

cargo-deny is MIT or Apache-2.0.

### 2.2 Random programs, checked against the oracle
**Later (manager):** after S1, as a backlog line in the plan's §7.
- **What:** a small generator of random, valid SCAD programs, written by us, sent to the oracle weekly; their `ECHO` output joins `spec/scad/expectations/generated/`.
- **Why:** it finds what the fixtures didn't think of, black box, within the clean room.

### 2.3 `cargo hack check --each-feature`
**Accepted (manager):** in S1.13. It proves rule 16; cargo-hack is MIT or Apache-2.0.

### 2.4 The conformance count in every PR's job summary
**Accepted (manager):** in S1.3.

### 2.5 The spike as a third oracle while porting
**Declined (manager): the spike's counts become the runner's floor instead.** Once an area is ported, its pass count never drops below the spike's: 43/46 fixtures, 340/371 probe lines, 6/6 corpus files (plan §7 and §8).

## 3. Reviews
### 3.1 Must-fixes name their source
**Accepted (manager):** in plan §4. Each must-fix starts with "RUST-n:", "AD-n:", "clean room:" or "taste:", so the retro counts them by source.

### 3.2 Pieces under about 600 changed lines
**Accepted (manager):** in plan §7.

### 3.3 A design sketch before the riskiest pieces
**Accepted (manager):** in plan §4, and in the rows for S1.4, S1.5 and S1.6c. A one-page sketch of types and invariants, answered by a reviewer before code starts.

### 3.4 A "Sources" section in the PR template
**Declined (manager): Appendix A and the reviewer's checklist cover it.**

## 4. The umbrella SCAD plan
**All accepted (Alex, 2026-12-19),** carried to forge by [forge#265](https://github.com/h3ckman/forge/issues/265), in a forge session:
- **4.1 AD-6:** the 20 s wall time is enforced by the host, through cancellation, since `std::time::Instant::now` panics on `wasm32-unknown-unknown`.
- **4.2 AD-6:** depth becomes "up to 10,000, the measured stack budget per platform", since WASM's stack is fixed at link time.
- **4.3 §4:** "identical `ECHO` lines" stays the bar. Accepted differences live in one reviewed file whose stale entries fail.
- **4.4 S1's exit:** at least an hour of `scad_parse` in total with no crash, two minutes on every PR and ten weekly; the same for `scad_eval` under small limits.
- **4.5 Decision 7:** Liberation Sans (regular and bold) first; Serif and Mono at S4, when a file needs them.
- **4.6 AD-2:** the resolver, the include graph and the symbol index live in the syntax crate. With it, AD-3's Rust signatures take a `SourceSet` and its `Resolved`.

## 5. The generators work
### 5.1 Geometry stops depending on generators
**Accepted (manager):** as Step 0's P0.4, which also takes #40's `error.rs` move, so those files have one writer.
- `CancelFlag` moves into `sampo3d-geometry`, and `sampo3d-generators` re-exports it, so the generators' public API, the FFI and Swift don't change.
- The generators implement the conversion from `GeometryError`.
- **Why:** layers point down (rust-analyzer's architecture; matklad on workspaces), and the SCAD crates stop pulling in the generators' manifests and serde.

### 5.2 Keep the SCAD path off the 96-gon defaults
**Accepted (manager):** in S1.11's acceptance. Every node kind built with `$fn = 7` gives the expected vertex counts.

## 6. Working setup
### 6.1 Architects read other repos through git
**Accepted (Alex, 2026-12-19):** a kit change, routed through the parent.
- **What:** allow read-only `git -C <path> show`, `ls-tree` and `log -p` in the architect guard.
- **Why:** this plan read forge through a web summary because the guard refused `git show` there.

### 6.2 One tracking issue for S1
**Accepted (manager):** done as [#44](https://github.com/h3ckman/sampo-3d/issues/44).
