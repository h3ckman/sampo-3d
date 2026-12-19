# Suggestions beside the SCAD S1 plan ([h3ckman/sampo-3d#38](https://github.com/h3ckman/sampo-3d/issues/38))

**Status:** proposed (2026-12-19); nothing here is decided · **Updated:** 2026-12-19

Proposals from the architect who wrote [`scad-s1.md`](scad-s1.md), drawn from everything read for it. Each one says what to change, why, what it costs, and who decides:
- **Alex:** scope, direction, anything public or license-related, the umbrella plan's decisions, and the rulebook (unless he hands rule edits to the director, the plan's question 4);
- **the manager:** small, reversible changes inside the effort.

Rule texts are written to drop into [`../conventions/rust.md`](../conventions/rust.md) as they are: at most three lines, then a `**Check:**` line (forge DOC-13). New rules take the next free numbers.

## 1. The rulebook
### 1.1 Prefer `#[expect]` to `#[allow]`, so stale exceptions fail (Alex)
- **What:** RUST-3's allow becomes an expect. #40's named exceptions become crate-level `#![expect(…, reason = "sampo3d#40: …")]`.
- **Why:**
  - Rust 1.81's `#[expect]` warns when the lint it silences no longer fires ([1.81 notes](https://blog.rust-lang.org/2024/09/05/Rust-1.81.0/)), and `-D warnings` turns that into an error;
  - once #40 fixes a crate, its exception must go;
  - the ratchet in plan §3 then enforces itself, instead of relying on review.
- **Cost:** none beyond P0.2. Clippy's `allow_attributes` lint forbids plain `allow`.
- **Rule text (replaces RUST-3):**
  > ### 3. Clippy finds nothing
  > Run `cargo clippy --workspace --all-targets --locked -- -D warnings`. Silence a lint only on one item, with `#[expect(lint, reason = "…")]`; a crate-wide `#![expect]` is for a tracked cleanup and names its issue.
  > **Check:** the same command (CI); `clippy::allow_attributes` and `clippy::allow_attributes_without_reason` are denied.
- **Config:** `allow_attributes = "deny"` and `allow_attributes_without_reason = "deny"` in `[workspace.lints.clippy]`.

### 1.2 Put the official docs first in the references (Alex)
- **What:** #40's edit 14. A first row: "The Rust Style Guide, Cargo, Clippy, rustdoc and the Nomicon: what they say wins". rust-analyzer's style guide gets the note "for an application: ignore its no-public-API rule".
- **Why:** first-party docs settle disputes, and the style guide's scope is a binary (its own text).
- **Cost:** one table edit.

### 1.3 Errors: lowercase, `Send + Sync`, checked by a test (Alex)
- **Why:** C-GOOD-ERR ([interoperability](https://rust-lang.github.io/api-guidelines/interoperability.html)); UniFFI errors are enums implementing `Error` ([UniFFI](https://mozilla.github.io/uniffi-rs/latest/types/errors.html)).
- **Cost:** one test per crate.
- **Rule text (replaces RUST-5):**
  > ### 5. Libraries return typed errors
  > A library's errors are a `thiserror` enum implementing `std::error::Error`, `Send + Sync + 'static`, with messages lowercase and without a trailing period; never `anyhow` in a library.
  > **Check:** each crate's `errors_are_send_sync` test (a generic `fn check<T: Send + Sync + 'static>()`); Review for the wording.

### 1.4 The lints for RUST-4, RUST-6, RUST-8 and RUST-9 (Alex)
These are #40's edits 1 to 6, worded.
- **Why:** the edits as #40 states them.
- **Cost:** P0.2.
- **Rule texts:**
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

### 1.5 New rules: boundaries, limits, determinism, integers, features, types (Alex)
- **Why:**
  - the Nomicon on unwinding into C ([FFI](https://doc.rust-lang.org/nomicon/ffi.html));
  - WASM panics abort ([wasm32](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html));
  - f64's platform-dependent precision and HashMap's arbitrary order ([f64](https://doc.rust-lang.org/std/primitive.f64.html), [HashMap](https://doc.rust-lang.org/std/collections/struct.HashMap.html));
  - release doesn't check overflow ([profiles](https://doc.rust-lang.org/cargo/reference/profiles.html));
  - features are additive ([features](https://doc.rust-lang.org/cargo/reference/features.html));
  - C-NEWTYPE;
  - dimforge's lesson on exposing a math library's types (forge `docs/research/dimforge.md`).
- **Cost:** P0.1 and P0.2; the exceptions are named in plan §3.
- **Rule texts:**
  > ### 12. Nothing unwinds across a C boundary
  > Every `extern "C"` or UniFFI entry point runs its body in `catch_unwind` and returns an error; release keeps `panic = "unwind"`.
  > **Check:** Review; a test per `-ffi` crate that a panicking call returns an error.

  > ### 13. Interpreters stop on limits, not panics
  > Code that runs user input (SCAD, `csg-program`) bounds depth, steps, sizes and memory, and checks a cancel flag; on WASM a panic aborts the host.
  > **Check:** each limit's test; the evaluator fuzz target under small limits (CI).

  > ### 14. Same input, same bits, everywhere
  > Transcendental math only through the crate's portable math module (`libm`); no hash-map order reaches output (`IndexMap`, `BTreeMap`); no clock in a library.
  > **Check:** `disallowed-methods` and `disallowed-types` in `rust/clippy.toml`; the conformance runs on macOS, Linux and WASM.

  > ### 15. Counts and indexes are checked
  > An integer made from input, or from a number, goes through a checked conversion; sizes multiply with `checked_*`.
  > **Check:** `clippy::cast_possible_truncation`, `cast_sign_loss` denied in the SCAD crates and the readers; Review.

  > ### 16. Features only add things
  > A Cargo feature never changes behavior or removes API; a switch for tests is a `--cfg` flag.
  > **Check:** Review; `cargo hack check --each-feature` (CI) if 2.3 is adopted.

  > ### 17. Named types at crate boundaries
  > A public geometry API takes `Point2`, `Point3`, `Size2`, `Size3` or `Affine3`, not a bare array or another library's type; kernel types stay inside `sampo3d-geometry`.
  > **Check:** Review.

### 1.6 Turn on `unreachable_pub` and keep RUST-11 small (Alex)
- **What:** RUST-11's check becomes `unreachable_pub = "deny"` ([rustc lints](https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html)).
- **Why:** #40 notes it would enforce "`pub(crate)` by default" mechanically.
- **Cost:** P0.2 measures the noise first. If more than about 50 hits, it starts as `#![expect]` in each existing crate (1.1).

### 1.7 Don't adopt the `restriction` group, or `arithmetic_side_effects`, yet (Alex)
- **Why:** Clippy says never to enable `restriction` whole ([Clippy](https://doc.rust-lang.org/clippy/)). `arithmetic_side_effects` would flag float arithmetic, which is the SCAD crates' everyday work. Rule 15's casts catch the real hazard: an `f64` becoming a count.
- **Cost:** none. Revisit at the W1 retro with the review counts.

## 2. Lints and CI
### 2.1 `cargo-deny` for licenses and duplicates (Alex: licenses)
- **What:** a `rust/deny.toml` whose allow-list is forge D-23's permissive licenses (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, BSL-1.0, Unicode, MPL-2.0), plus `cargo deny check licenses bans` in `rust.yml`.
- **Why:** the user's standing rule checks every dependency against D-23, and today that's review only. cargo-deny is MIT or Apache-2.0.
- **Cost:** half a day; the first run may surface a license to confirm.

### 2.2 Grammar-based differential testing against the oracle (manager)
- **What:**
  - a small generator of random, valid SCAD programs (expressions, comprehensions, ranges, `let`, recursion), written by us;
  - its files go to the oracle weekly;
  - their `ECHO` output joins `spec/scad/expectations/generated/`.
- **Why:** the fixtures cover what we thought of; random programs find what we didn't, black box, within the clean room. That's the cheapest way to reach S4's 99% of BOSL2.
- **Cost:** 1–2 days; oracle minutes weekly. After S1, or in W3 with a spare slot.

### 2.3 `cargo hack check --each-feature` (manager)
- **What:** proves rule 16 for the crates that have features (`sampo3d-ffi`).
- **Why:** feature unification hides a crate broken alone, as AD-9 says of builds.
- **Cost:** a CI step; cargo-hack is MIT or Apache-2.0.

### 2.4 Publish the conformance count on every PR (manager)
- **What:** the runner writes "fixtures 43/46 → 45/46; corpus 6/6; probe lines 340/371 → 352/371" to the job summary.
- **Why:** plan §7's refresh point, without anyone opening artifacts.
- **Cost:** an hour.

### 2.5 Run the spike as a third oracle while porting (manager)
- **What:** keep `spike/scad-own` buildable, and diff its `ECHO` and measures against the new crates on the corpus, until S1.11 lands.
- **Why:** a regression during the rework shows the same day, not at the exit.
- **Cost:** a script and a CI-free local run per piece; drop it after W2.

## 3. Reviews
### 3.1 Must-fixes name a rule or an AD (manager)
- **What:** each numbered must-fix starts with its source: "RUST-6:", "AD-4:", "clean room:", or "taste:".
- **Why:** the retro (plan §4) then counts by rule in minutes; "taste" findings that recur become rules.
- **Cost:** none.

### 3.2 Pieces stay under about 600 changed lines (manager)
- **What:** a piece bigger than that splits before review.
- **Why:** reviews of long diffs miss more; the plan's pieces are sized to fit.
- **Cost:** sometimes one more PR.

### 3.3 A design check before the three riskiest pieces (manager)
- **What:** for S1.4 (the resolver), S1.5 (values and frames) and S1.6c (limits and the stack), the engineer posts a one-page sketch of types and invariants on the issue, and a reviewer answers before code starts.
- **Why:** these three shape everything after them, and changing them later costs days.
- **Cost:** about an hour each.

### 3.4 A "Sources" section in the PR template (manager, with the kit owner)
- **What:** `.github/pull_request_template.md` gains "Sources (clean room): manual pages, probes, fixtures, log rows".
- **Why:** `docs/scad/clean-room.md` asks every SCAD PR for it; a template makes it hard to forget.
- **Cost:** three lines. Check first whether the template is a kit file.

## 4. The umbrella SCAD plan (all Alex)
### 4.1 AD-6: wall time belongs to the host
- **What:** AD-6's 20 s becomes "enforced by the host through cancellation".
- **Why:** `std::time::Instant::now` panics on `wasm32-unknown-unknown`, so a library limit on time can't be portable.
- **Cost:** a sentence.

### 4.2 AD-6: depth is measured per platform
- **What:** "depth 10,000" becomes "up to 10,000, the measured stack budget per platform"; plan §5.4.
- **Why:** WASM's stack is fixed at link time.
- **Cost:** a sentence; S1.6c measures it.

### 4.3 §4: a known-differences file is the formal escape hatch
- **What:** "identical `ECHO` lines" stays the bar. Every accepted difference (`version()`, last-bit math, unprobed `rands` seeds) lives in one reviewed file whose stale entries fail.
- **Why:** without it, "identical" quietly becomes "mostly"; with it, every exception is visible.
- **Cost:** none; plan §8 builds it.

### 4.4 S1's exit: put a number on "fuzzed with no panic"
- **What:** at least an hour of `scad_parse` in total with no crash, two minutes on every PR, ten weekly; and the same for `scad_eval` under small limits.
- **Why:** "fuzzed" without a number can't fail.
- **Cost:** CI minutes.

### 4.5 Decision 7: bundle Liberation Sans only, until a file needs the others
- **What:** ship Sans (regular and bold) first; Serif and Mono at S4, when a corpus file uses them.
- **Why:** each font family adds app size for every user (forge D-38 keeps the app sellable and lean); S1 and the first slice need Sans only.
- **Cost:** none now; a font list to extend later.

### 4.6 AD-2: the resolver lives in the syntax crate
The plan's question 1; listed here so the umbrella plan's text follows.

## 5. The generators work
### 5.1 Turn round the dependency between geometry and generators (generators manager, director reviews)
- **What:** `sampo3d-geometry` depends on `sampo3d-generators` (`rust/crates/sampo3d-geometry/Cargo.toml`, line 14), for `BuildError` and the `Context`'s cancel flag (`src/lib.rs`, lines 12–15). Move `CancelFlag` and the error conversion down: into geometry, or into a tiny `sampo3d-cancel`. Then generators depend on geometry, not the reverse.
- **Why:**
  - today every SCAD crate pulls in the generators' manifests, serde and settings through `sampo3d-csg`;
  - layers should point down (rust-analyzer's architecture; matklad on workspaces).
- **Cost:** half a day to a day. Paths change inside Rust only, with no Swift or FFI change. Best before S1.8.

### 5.2 Keep the SCAD path off the 96-gon defaults (manager)
- **What:** `sampo3d-csg` calls only the geometry functions that take a fragment count. A test builds every `Node` kind with `$fn = 7` and checks the vertex counts.
- **Why:** S0's geometry spec forbids `DEFAULT_SEGMENTS` on the SCAD path. One forgotten call would pass every volume tolerance at fine counts and fail only at coarse ones.
- **Cost:** a test.

## 6. Working setup
### 6.1 Let architects read other repos through git (Alex: settings)
- **What:** allow read-only `git -C <path> show`, `ls-tree` and `log -p` in the architect guard.
- **Why:**
  - this plan read forge's plan, support matrix, research and D-69 through a web summary, because the guard refused `git show` there (plan §13);
  - forge's main checkout was also behind `origin/main`;
  - a summary can drop numbers.
- **Cost:** a guard edit, which is Alex's.

### 6.2 One tracking issue for S1 (manager)
- **What:** open a sampo-3d issue "SCAD S1: engine core" under forge-ios#375 with `track.py`, and point the plan, the pieces and the retros at it.
- **Why:** #38 is also cited as the one-XCFramework issue (VK-14), and S1 is several weeks of work with its own retros.
- **Cost:** minutes.
