# Plan: SCAD S1, our own OpenSCAD-language engine ([h3ckman/sampo-3d#38](https://github.com/h3ckman/sampo-3d/issues/38))

**Status:** proposed (2026-12-19), for the director and Alex · **Updated:** 2026-12-19

**Goal:** S1 of forge `docs/plans/scad-engine.md` (forge D-69): three crates, `sampo3d-scad-syntax`, `sampo3d-csg` and `sampo3d-scad`, plus the geometry additions and a test CLI. They read any `.scad` file, evaluate it, and build it on the geometry core within §4's tolerances of OpenSCAD 2026.11. They're built on the spike's design, reworked to the Rust rulebook, and checked against it the whole way (Alex, 2026-12-19: "Plan A, our own, building on the spike but constantly checking conventions, improving rust rules").

**What this plan would change** (the director takes these to Alex; nothing here is decided):
- **AD-2's wording:** the resolver, the include graph and the symbol index move from `sampo3d-scad` into `sampo3d-scad-syntax`. AD-2's own reason for splitting the crates is that an editor or the web shouldn't carry the evaluator, and those three pieces have no geometry in them. This is question 1.
- **D-69's record:** S0 settled A over C1 (Alex, 2026-12-19). The fork stays only as a black-box second oracle. The director records that in forge.
- **The rulebook:** Step 0 adds #40's edits and the SCAD rules to [`../conventions/rust.md`](../conventions/rust.md). This is question 4.

**Suggestions beyond this plan**, for the rulebook, the lints, reviews, the umbrella plan and the generators work, are in [`scad-s1-suggestions.md`](scad-s1-suggestions.md).

## 1. The question and its constraints
**The question:** how to turn the spike (about 5,300 lines, our own clean-room code) into S1's crates, so that they are born under the rulebook and stay under it, and in what order, in pieces one engineer each can build.

**What binds it:**
- **forge D-69:**
  - a clean-room engine, MPL-2.0, in this repo, on the pure-Rust Manifold;
  - `version()` reports 2021.01;
  - portable math;
  - limits on every run, and no I/O.
- **The umbrella plan's architecture decisions:**
  - AD-1: Rust, with a Swift surface at S2;
  - AD-2: the crates and their boundaries;
  - AD-3: the Rust API: `parse`, `customizer`, `Engine::render`, `sampo3d_csg::build`;
  - AD-4: the CSG tree, hashing, the cache, named types and `indexmap` order;
  - AD-5: `libm`, degree trig, the fragment rules;
  - AD-6: the limits (20 s, 500 M steps, depth 10,000, lists of 10 M, 5 M triangles, a 256 MB cache, `include` depth 64) and paths;
  - AD-9: testing;
  - AD-10: a support matrix generated from conformance results.
- **§4's tolerances:**
  - volume within 0.1%, surface within 0.5%, bounds within 0.01 mm;
  - the same piece count, and identical `ECHO` lines;
  - the math-library rerun rule.
- **S1's exit (the umbrella plan's S1 row):**
  - the marble-run look-alike and the five models match within tolerance on macOS and Linux;
  - every corpus file gives identical `ECHO` lines and piece counts on macOS, Linux and WASM, over two runs;
  - the parser has been fuzzed with no panic.
- **S0's findings** (`docs/scad/oracle.md` and `docs/scad/geometry-additions.md` on `feat/scad-s0`):
  - copy OpenSCAD's degree handling exactly: the exact table at multiples of 30° and 45°, the folds, the constants π/180 and 180/π, snapped inverses, and the signs of zero;
  - use `libm` for everything else;
  - copy the `echo` number format;
  - `rands` is MT19937 with the C++ standard's `generate_canonical`;
  - ranges compute `start + i × step`, with a tolerance at the end;
  - solids may touch along an edge.
- **The style bar:** the rulebook, with its seven references and the official docs (Appendix A). Each design choice below names the guidance it rests on.
- **S1 doesn't include `sampo3d-scad-ffi`:** that's S2 in the umbrella plan. S1 keeps the Rust API ready for a thin FFI, as AD-3 describes.

## 2. Where we start
| Piece | The spike has (`spike/scad-own`, `d44a3b3`) | The review found | S1 does |
|---|---|---|---|
| Parser | Recursive descent; never fails; spans on statements and expressions; depth and chain caps | No spans on arguments or list elements; comments dropped | Keep it. Add spans, keep comments (trivia), give syntax errors codes |
| Names | Linear search through `Vec` frames, by string | Slow at BOSL2's scale | A resolver pass: names interned, plain variables given slots |
| Values | `Value<'a>`, borrowing the syntax tree; closures hold `Rc<Frame>` | The lifetime constrains `include`; closures can leak through cycles | Values own their data, with no lifetime; frames in a per-run arena (§5.3) |
| Evaluator | Recursive; tail calls in a loop; depth and step caps; a 1 GiB stack in the CLI | No cancellation, no memory limit; string errors with no kinds or call trace | Limits as typed errors; a cancel check; a stack budget measured per platform; kinds and traces |
| Loader | `Loader` trait; links keyed by statement address | Fragile keys | A `FileResolver` trait, statement ids, the path rules of AD-6 |
| Tree | `Node` with `Affine3`, `Size3`, `FragmentRule` | No hashing or cache; no color or `#`/`%`; 2D is raw `[f64; 2]`; `Point3` unused | Named 2D and 3D types; color and modifier nodes; canonical hashing and a cache (AD-4) |
| Math | `sind`/`cosd`/`tand` by quadrant; inverses snapped within 1e-12 | The 1e-12 has no logged source | Rebuild from S0's model; snap only where the probe shows a snap |
| Geometry | `Solid::transform`, `triangles_f64`, `offset_segments` | Polyhedron positions go through `f32`; two concave `minkowski` children refused | S0's additions list, with `f64` polyhedra and the general Minkowski sum |
| Results | Bolt matches to 7.4e-8 in volume; 6/6 corpus files; 43/46 fixtures; 340/371 probe lines | `text` missing; twisted `linear_extrude` 1.1% low; `rands` not yet identified (S0 has since found it) | Each gap becomes a piece with its fixture |

**From the design review, take these ideas,** restated in our words. Nobody writing S1 reads the fork's code (§9):
- an injected file resolver;
- errors contained per top-level statement;
- a compatibility manifest that generates the support matrix;
- oracle-golden harnesses;
- color and modifier nodes with preview and final modes;
- a symbol index;
- fuzzing in CI, with committed reproducers;
- an arena or `Weak` for closures;
- spans on arguments and list elements.

## 3. Step 0: conventions first
Nothing in S1's crates lands until Step 0 has merged. The crates are then created under the gates, so they never need a cleanup.

| # | Piece | Files | Done when |
|---|---|---|---|
| P0.0 | **S0 lands on the base, renamed.** `viewportkit-scad-oracle` becomes `sampo3d-scad-oracle`; `docs/scad/` registered in `docs/layout.toml` (S0 does this already) | S0's files | `feat/scad-s0` merged into `feat/generators`; the expectations check passes |
| P0.1 | **The rulebook update:** #40's 14 edits, plus the SCAD rules Alex approved from the dimforge review. Each rule at most three lines, with its check. The suggestions file proposes exact wording | `docs/conventions/rust.md`, `../CONVENTIONS.md`'s table if a prefix changes | The docs check passes; under 400 lines (the rulebook cap) |
| P0.2 | **The machine checks:** the workspace's lints, `rust/clippy.toml`, the named exceptions in existing crates, and three CI steps | `rust/Cargo.toml`, `rust/clippy.toml`, crate roots (one attribute each), `.github/workflows/rust.yml` | `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo doc` pass on the base. The PR body shows each new gate failing on a local scratch change (no push to test CI) |
| P0.3 | **manifold-rust moves to `6cf9935`** (from `8eb0202`): exact `sind`/`cosd` for huge angles, and `CancelToken::from_flag`, so a cancel reaches inside one boolean | `rust/Cargo.toml`, `rust/Cargo.lock`, `sampo3d-geometry` where it cancels | Geometry and generator tests pass; the catalog's vectors pass natively and on WASI; the license is unchanged (Apache-2.0) |

**The lints P0.2 sets** (a proposal: the engineer checks each name against Clippy 1.85's list, since the toolchain is 1.85.1):
- `[workspace.lints.rust]`: `missing_docs`, `unsafe_code` and `unsafe_op_in_unsafe_fn`, all `deny`.
- `[workspace.lints.clippy]`, all `deny`: `undocumented_unsafe_blocks`, `unwrap_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `allow_attributes_without_reason`, `missing_errors_doc`, `missing_panics_doc`, `disallowed_methods`, `disallowed_types`. These are individual lints, never whole groups (Clippy's docs).
- `needless_range_loop = "allow"` stays, with a comment saying why: Cargo's lint table can't carry a `reason`.
- **`rust/clippy.toml`, one file for the workspace.** Clippy stops at the first `clippy.toml` it finds walking up from the crate, so a crate's own file would hide this one (Clippy's configuration docs). It holds:
  - `msrv = "1.85"`, and `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests` and `allow-dbg-in-tests`, each where 1.85 has it;
  - `disallowed-methods`, each with a `reason`:
    - `f64::sin`, `cos`, `tan`, `sin_cos`, `asin`, `acos`, `atan`, `atan2`, `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log`, `log2`, `log10`, `powf`, `powi`, `cbrt`, `hypot`, the hyperbolic functions, `to_radians` and `to_degrees` (their precision "varies by platform", the f64 docs);
    - `f64::min` and `f64::max`, which may return either zero's sign (S0: OpenSCAD returns the first argument);
    - `std::time::Instant::now`, which panics on `wasm32-unknown-unknown`;
  - `disallowed-types`: `std::collections::HashMap` and `HashSet` (their iteration order is arbitrary); `IndexMap` or `BTreeMap` instead.
- **Named exceptions, a ratchet for #40:** each existing crate that breaks a new lint gets one crate-level `#![allow(…, reason = "sampo3d#40: …")]`. #40 removes them, and the list only shrinks (Review).
  - Known so far: `missing_docs` in `sampo3d-generators` and `sampo3d-render`;
  - `unsafe_code` in `sampo3d-render`'s C API and the `-ffi` crates;
  - `disallowed_methods` wherever existing code calls `f64` trig: P0.2 counts the calls first;
  - `HashMap` where it's used.
- **CI steps added to `rust.yml`** (not `scripts/check.sh`, which is a kit file and asks Alex):
  1. `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` on Linux;
  2. **Each crate alone:** `cargo build -p <crate> --locked`, natively and for `wasm32-unknown-unknown`, for every crate in `WASM_CRATES` (AD-9: feature unification can hide breakage);
  3. **The syntax crate has no geometry:** `cargo tree -p sampo3d-scad-syntax -e normal,build` must not list `sampo3d-geometry`, `sampo3d-csg` or `manifold-rust`. Until the crate exists, the step passes and says so.

**#40, in parallel:** it doesn't block S1, with one exception. `sampo3d-geometry/src/error.rs` moves to `thiserror` before S1's geometry pieces touch that crate, so the file has one writer at a time. #40's other crates (generators, render, formats-ffi, text) share no files with S1.

**Rules per S1 crate** (Appendix A has the full bar):

| Crate | `unsafe` | Determinism | Errors | Builds | Notes |
|---|---|---|---|---|---|
| `sampo3d-scad-syntax` | forbidden | no math beyond parsing numbers (`str::parse`, correctly rounded) | `SyntaxError` kinds as data, never `Err`: parsing never fails (RUST-7) | alone, native and WASM | no dependency on geometry (CI); fuzzed |
| `sampo3d-csg` | forbidden | the one portable math module; `indexmap` order; canonical keys | `thiserror` `BuildError`, `Send + Sync + 'static` | alone, native and WASM | manifold-rust's types never appear |
| `sampo3d-scad` | forbidden | math only through `sampo3d_csg::math`; no `Instant` | `thiserror` `ScadError` with kinds and traces | alone, native and WASM | `checked_*` on counts and indexes; limits instead of `catch_unwind` (WASM can't catch a panic) |
| `sampo3d-geometry` (additions) | forbidden | rotations from the kernel's `sind`/`cosd` | existing `GeometryError` (after #40) | already in `WASM_CRATES` | named types in new signatures; kernel types stay inside |
| `sampo3d-scad-oracle` (tools) | forbidden | as the engine | a binary: `anyhow` allowed | native only | never shipped; not in the XCFramework |
| `sampo3d-scad-ffi` (S2) | allowed, by name | none of its own | UniFFI errors from `thiserror` | iOS, macOS | `catch_unwind` round every call; the bindings-drift check |

## 4. Checking conventions all the time
Light enough to run on every piece:
- **The gates do most of it.** From Step 0, format, Clippy with the lints above, `cargo doc`, the isolated builds, the dependency check, the conformance runner (§8) and fuzzing all fail CI. Nobody has to remember them.
- **One reviewer per piece, at the piece's SHA.** A Reviewer session, never the author's, reads the diff against the checklist below. It posts "ok" or numbered must-fixes as a GitHub review at that SHA. The clean-room protocol adds a second look when AI wrote most of a piece, which is every S1 piece: the manager skims provenance (the log rows, the cited fixtures and probes) before merging. That's minutes, not a second full review.
- **The reviewer's checklist** (the brief links Appendix A):
  1. **Rules Clippy can't see:**
     - RUST-5: `thiserror`, lowercase messages, `Send + Sync + 'static`;
     - RUST-11: `pub(crate)` by default (C-STRUCT-PRIVATE);
     - named types at boundaries (C-NEWTYPE, AD-4);
     - `checked_*` on integer counts;
     - features only add things;
     - no allocation in hot loops without need (rust-analyzer's style guide).
  2. **The architecture:**
     - no kernel calls during evaluation (AD-4);
     - `indexmap` order wherever output is built;
     - limits reached before any panic (Rhai's model);
     - a new public item has a doc and, if it can fail, `# Errors` (C-FAILURE).
  3. **The clean room** (`docs/scad/clean-room.md`, "Reviewing SCAD code"): every magic number or special case cites a probe, a fixture or a manual page; the log rows exist; expected values come from the oracle or from first principles.
  4. **Tests:** the piece's acceptance list, run as stated; test names a non-Rust reader understands ("`sin(90)` is exactly 1", AD-9).
- **A short rulebook retro after each wave** (W0 to W3, §7):
  - **Who:** the effort's manager.
  - **What:**
    - a comment of at most 20 lines on the S1 issue, counting the wave's must-fixes by rule;
    - for any kind of finding seen twice, a proposed lint, a new rule or a clearer rule;
    - one PR to `docs/conventions/rust.md` if a rule changes.
  - **Who approves:** the director approves that PR, and Alex hears about it in the wave's report (question 4).
  - **Time:** about 30 minutes.

## 5. Architecture
For each part: what the spike has, what changes, and why, with the guidance each choice rests on.

### 5.1 The crates and their boundaries
- **`sampo3d-scad-syntax`:**
  - *Consumes:* source text, and a `FileResolver` for `include` and `use`.
  - *Produces:*
    - `Parse`: the tree, its diagnostics and its trivia;
    - `SourceSet`: every file reached, with the include graph;
    - `Resolved`: slots, captures and unresolved names;
    - `SymbolIndex`.
  - *Depends on:* nothing but `indexmap`.
- **`sampo3d-csg`:**
  - *Consumes:* a `Node` tree of resolved numbers.
  - *Produces:* `Parts`: solids and shapes with colors, findings, and cache statistics.
  - *Owns:* the portable math module (`sampo3d_csg::math`).
  - *Depends on:* `sampo3d-geometry` and `libm`.
- **`sampo3d-scad`:**
  - *Consumes:* a `SourceSet` with its `Resolved`, the values (Customizer overrides), a `Run` (mode, `$t`, limits, cancel flag) and the `Context`.
  - *Produces:* `Evaluated`: the `Node`, the messages in order (`ECHO`, warnings, each with its trace), and an optional `ScadError`.
  - *Also:* `Engine::render`, which evaluates and then calls `sampo3d_csg::build` (AD-3).
- **Why these lines:**
  - parser → syntax tree → semantics, each crate an API boundary (rust-analyzer's architecture);
  - a flat `crates/` folder, each folder named exactly like its crate (matklad, RUST-10);
  - AD-2's reason for the split: an editor or the web takes the syntax crate alone.
- **The check:** the CI dependency step from P0.2.

### 5.2 The resolver (new; question 1 places it)
- **What it does,** after parsing and before evaluation:
  - interns every name to a `Symbol(u32)`;
  - builds the scope tree;
  - gives each plain variable a `(depth, slot)`, with hoisting applied: the last assignment's value sits at the first one's position (fixture 02);
  - binds each function and module call to a definition, lexically or through `use`;
  - marks the scopes in which a function literal captures anything.
- **`$` variables stay dynamic:** they're looked up by symbol through callers, as the spike does now.
- **An unresolved name isn't an error at resolve time.** It's marked, and the evaluator warns only when it evaluates it, because the oracle warns at run time (fixture 03).
- **The symbol index** is a by-product: definitions, references and scopes, with spans, for the editor's outline and go-to-definition.
- **The include graph** comes from the spike's loader, keyed by statement ids instead of addresses. It keeps AD-6's rules: beside the file first, then each library root; `..` can't leave a root; depth 64.
- **Why:**
  - lookups become array indexes instead of string comparisons (the review);
  - the evaluator no longer borrows the tree, so `include` stops shaping lifetimes;
  - "parsing never fails" carries over: resolving never fails either, it records (rust-analyzer's architecture).

### 5.3 Values: three options
| Option | How | Cost | Rules out |
|---|---|---|---|
| **A. A per-run arena** (recommended) | `Value` owns its data: `Rc<str>`, `Rc<[Value]>`, `Range`, `Function(Rc<Closure>)`. A closure holds the function literal's id and an `EnvId`, an index into a per-run frame arena. Frames for scopes the resolver marked as capturing live in the arena until the run ends; every other frame is pushed and popped on a stack | About a day; the frame-reuse rule needs tests | Nothing: closures that outlive their call (BOSL2 returns them) just work. The arena's size counts toward the memory limit |
| B. `Rc` frames, `Weak` back-references | As the spike, but a frame refers to closures through `Weak` | Small | A closure returned from a function loses its frame when the call ends, so returned closures break |
| C. `Rc` frames, and accept the leaks | As the spike | None now | An engine that lives across many renders (the editor at S3) grows with each one |

**Recommendation: A.** It's the only option without a correctness or memory hole. The resolver gives us the capture marks for free. Rhai's model points the same way: an engine owns what a run allocates, and the limits bound it.

### 5.4 The evaluator: recursion and limits
| Option | How | Cost | Risk |
|---|---|---|---|
| **A. Recursive, on an engine thread with a measured stack** (recommended) | The spike's walker. `Engine::render` runs it on a thread it spawns, with a fixed stack: 256 MB of reserved address space natively, and a link-time stack size on WASM. The depth limit is the smaller of AD-6's 10,000 and the stack divided by the bytes one level uses, measured in a test on each platform | Small: the spike already works this way | WASM's stack is a link-time constant, so a deep file may hit the measured cap before 10,000 |
| B. An explicit stack (continuations) | Evaluation state on the heap; no host recursion | 3–5 days; slower to write and to read | Low, once built |
| C. Grow the stack on demand (`stacker`-style) | Grow the stack when it runs low | Small natively | No help on WASM, the platform that needs it |

**Recommendation: A, with B as the fallback** if the measurement in S1.6c shows WASM can't reach depth 2,000 within 64 MB. scadqr is the deepest corpus file; the measurement records its own peak depth.

**The rest of the evaluator:**
- **Limits:**
  - steps, call depth, list length, string length, the estimated memory, `include` depth and triangles;
  - each a `LimitKind` in a typed error, as Rhai bounds operations, call levels and sizes;
  - "any panic is a bug" (Rhai): on WASM a panic aborts and can't be caught, so the limits must fire first.
- **Cancellation:**
  - `CancelFlag` (the generators' `Context`) is polled every 4,096 steps and between geometry operations;
  - inside a boolean, it's polled through `CancelToken::from_flag` (P0.3).
- **The 20 s wall time is the host's:** the Swift side cancels after 20 s. Rust has no clock it may read on WASM.
- **Errors:**
  - **The error type:** `ScadError { kind, diagnostics }`, where `kind` is `Syntax`, `Evaluation`, `Geometry` or `Limit(LimitKind)` (AD-3).
  - **Each diagnostic** carries:
    - a stable code;
    - a severity;
    - its file and span;
    - a lowercase message;
    - its trace: the calls that led there, each with a name, file and span.
  - **The types** are made with `thiserror` and are `Send + Sync + 'static` (C-GOOD-ERR, RUST-5).
- **Containment:** two modes, chosen per run.
  - `Strict` stops at the first error. The conformance runner and final exports use it.
  - `PerStatement` keeps evaluating the other top-level statements and marks the result partial, for the editor.

  The default the app uses is question 2. That the oracle stops at an error is S0's fixture 14; a probe confirms it for a geometry error.
- **Integer safety:**
  - numbers are `f64`;
  - every count, index or size taken from one goes through one `checked` conversion helper (NaN, negative or too large gives a warning or a limit error);
  - counts multiply with `checked_mul`. Release builds don't check overflow (Cargo's profiles).

### 5.5 The CSG tree, hashing and the cache (AD-4)
- **The tree:**
  - the spike's `Node`, with named types throughout: `Point2`, `Point3`, `Size2`, `Size3`, `Affine3` (3×4, rows), and `Affine2` for 2D maps if `Shape::transform` needs it;
  - `Color { rgba, children }`;
  - `Modifier { Highlight | Background, children }`;
  - `!` and `*` resolved by the evaluator (fixture 40b).
- **Where the types live:** in `sampo3d-geometry` (`types.rs`), because the geometry additions take them. `sampo3d-csg` re-exports them. They're plain arrays wrapped in newtypes (C-NEWTYPE): `From<[f64; 3]>` conversions, `Debug`, `Clone`, `Copy`, `PartialEq` (C-DEBUG, C-COMMON-TRAITS). glam isn't at any boundary.
- **Hashing:**
  - a canonical encoding of each node's kind and parameters, with −0 as 0 and every NaN as one NaN, plus its children's keys;
  - hashed with one fixed algorithm, never a per-process hasher; FNV-1a over 64 bits is enough;
  - a cache hit compares full keys.
- **The cache:**
  - an LRU of built `Solid`s and `Shape`s, bounded by triangles (256 MB on a phone), owned by the engine;
  - `Send + Sync`, so renders on different threads share it (C-SEND-SYNC);
  - whether manifold-rust's types are `Send` is a gap, checked first in S1.8.
- **Parts:**
  - top-level objects stay separate parts until export;
  - colors travel through booleans by original ID and group the parts;
  - in preview mode, `#` and `%` subtrees become extra parts, marked.

### 5.6 Portable math (AD-5, S0)
- **One module, `sampo3d_csg::math`, the only place that calls `libm`.** The evaluator's built-ins and the tree's rotations both use it. The ban list in `rust/clippy.toml` enforces it.
- **It copies S0's model:**
  - `fmod` reduction;
  - folds to ±45° for `sin` and `cos`, and to ±90° for `tan`;
  - one multiplication by the constant π/180;
  - the exact table at multiples of 30° and 45°;
  - the signs-of-zero table;
  - the inverse functions' snapped results, at exactly the cases the probe shows, with 180/π;
  - `log(x)` as `ln(x) / ln(10)`;
  - `min` and `max` returning their first argument on ±0;
  - `-2 ^ 2` is −4.
- **The spike's general 1e-12 snap goes.** No logged source supports it.
- **NaN for angles from 1e20 up** follows the probe. Where the threshold sits between 1e16 and 1e20 is S0's next probe, which S1.2 adds.
- **The rerun build** for §4's math-library rule is a `--cfg scad_platform_math` build that swaps `libm` for `std`. It's a cfg, not a Cargo feature, because features must only add things (Cargo's features docs), and a cfg can't leak into a shipped build through unification. It's built only in the conformance job.

### 5.7 Comments, the formatter and the Customizer
- **Options:** a full lossless syntax tree in the rowan style, or **a trivia table beside the tree** (recommended).
  - The lexer keeps every comment and run of whitespace as a token with its span, in a side list.
  - A test proves that the tokens plus the trivia rebuild the source byte for byte.
- **Why:** the Customizer (S2) reads comments by position relative to top-level assignments. The formatter (S2) interleaves comments by span. Neither needs a second tree.
- **The cost of being wrong:** if the formatter needs more, rowan can come later behind the same `Parse`. The trivia stay.
- **In S1:** the trivia table and its round-trip test. The formatter and the Customizer are S2's.

### 5.8 The file resolver
- **The trait:** `FileResolver::read(&self, path: &SourcePath) -> Result<Arc<str>, ResolveError>`, injected into the `SourceSet`.
- **Its implementations:**
  - an in-memory one for tests and WASM;
  - a file-system one, for the CLI and the corpus;
  - a sandboxed one, the app's, at S3.
- **The path rules** (AD-6) live in `SourceSet`, not in each resolver, so every resolver gets them.

### 5.9 Text
- **What S1 builds:**
  - Liberation Sans in `third_party/fonts`, OFL-1.1 (decision 7; checked against forge D-23 and listed in `rust/NOTICE.md`);
  - a size mode fitted to fixture 24's areas and bounds;
  - curves flattened by fragment count, through `sampo3d-text`.
- **Not in S1:** other fonts (S4).

## 6. Interfaces at a glance
The S1 surface; names may change in review, the shapes shouldn't.
- **Syntax:**
  - `sampo3d_scad_syntax::parse(&str, SourceId) -> Parse`;
  - `SourceSet::load(main, &dyn FileResolver, &[LibraryRoot]) -> SourceSet`, which keeps its errors inside;
  - `resolve(&SourceSet) -> Resolved`;
  - `Resolved::symbols() -> &SymbolIndex`.
- **The engine:**
  - `sampo3d_scad::Engine::new(Limits)`;
  - `Engine::evaluate(&SourceSet, &Resolved, &Values, &Run) -> Evaluated`;
  - `Engine::render(…) -> Result<Rendered, ScadError>`.
- **The tree:**
  - `sampo3d_csg::build(&Node, &Cache, &Context) -> Result<Parts, BuildError>`;
  - `sampo3d_csg::math::{sind, cosd, tand, asind, acosd, atand, atan2d, …}`.
- **The geometry additions** (S0's spec, with named types):
  - `Solid::transform(Affine3)` and `Shape::transform`;
  - `resize`;
  - `Shape::offset_with`;
  - `Shape::revolve_from`;
  - `Shape::hull_points`;
  - `Solid::sphere_rings`;
  - `Solid::from_polyhedron(&[Point3], &[Vec<u32>]) -> (Solid, Vec<Repair>)`;
  - `Solid::minkowski_all` and `Shape::minkowski_all`;
  - `Solid::to_meshes_by_original`.
- **The CLI** (`sampo3d-scad-oracle`):
  - `scad-run <file>` prints `ECHO` lines, warnings, and the measure JSON `scad-measure` prints;
  - `scad-conformance` runs the expectations.

## 7. Work breakdown
Each piece is one engineer and one PR into `feat/scad-s1`, which is cut from `feat/generators` after Step 0. "Lane" marks what can run at once (two sessions build at a time). Each acceptance list includes the gates of §4 and the reviewer's checklist.

### W0: Step 0 (§3)
P0.0, then P0.1 and P0.2 together (docs, then config), then P0.3. #40's `error.rs` piece runs beside them.

### W1: foundations
| # | Piece | Files | Acceptance | Lane, after |
|---|---|---|---|---|
| S1.1 | **Syntax crate:** port the spike's lexer and parser under the new names; spans on arguments and list elements; `SourceId`; trivia; syntax-error codes; the `scad_parse` fuzz target with seeds from `spec/scad` | `rust/crates/sampo3d-scad-syntax/**`, `rust/fuzz/fuzz_targets/scad_parse.rs`, `rust/fuzz/Cargo.toml` | The spike's parser tests pass; trivia round-trip on every fixture and corpus file; 10 minutes of fuzzing with no crash; it builds alone on WASM | A, after W0 |
| S1.2 | **Named types and portable math:** `types.rs` in geometry; the `sampo3d-csg` skeleton with `math`; the probe for the NaN threshold | `sampo3d-geometry/src/types.rs`, `lib.rs` (exports); `rust/crates/sampo3d-csg/{Cargo.toml,src/lib.rs,src/math.rs}`; `spec/scad/probe/trig-huge.scad` | Unit tests reproduce `probe/trig`, `inverse-trig` and `powers` bit for bit, except the listed known differences (`exp(1)`, `pow(10, 23)`) | B, after W0 |
| S1.3 | **The conformance runner and the CLI, harness first:** reads `spec/scad/expectations/**`; compares `ECHO` lines exactly and measures against §4; writes results JSON and the generated support matrix; adds `spec/scad/compat.toml` (feature → fixtures and probes → `implemented` or `verified`) and `spec/scad/known-differences.toml` (each difference with its reason and source) | `rust/crates/sampo3d-scad-oracle/src/bin/*`, `spec/scad/compat.toml`, `spec/scad/known-differences.toml` | It runs against a stub engine, with everything failing, listed. It fails on a regression of a `verified` entry, and on a known difference that now passes (stale) | B, after S1.1 |
| S1.4 | **Sources and resolver:** `FileResolver`, `SourceSet`, interning, scopes and slots, capture marks, unresolved marks, `SymbolIndex` | `sampo3d-scad-syntax/src/{source,resolve,symbols}.rs` | Fixtures 03, 12 and 13 resolve as the oracle runs them; `..` can't leave a root; an `include` cycle and depth 65 are diagnostics; symbol-index unit tests | A, after S1.1 |
| S1.5 | **Values and frames:** `Value`, `Closure`, the frame arena with stack discipline, dynamic `$` lookup, size accounting | `rust/crates/sampo3d-scad/src/{value,env}.rs`, `Cargo.toml` | Unit tests. A closure-returning file rendered 1,000 times in one engine keeps memory flat (a leak test) | A, after S1.4 |
| S1.6a | **Expressions:** operators, comparisons, ranges (S0's rules), comprehensions, `let`, `echo` and `assert` as expressions, tail calls, the `echo` number format | `sampo3d-scad/src/eval/expr.rs`, `src/print.rs` | Fixtures 01, 06, 07, 08, 15; probes `echo-format`, `ranges` and `ranges-degenerate` | A, after S1.5 |
| S1.6b | **Statements:** hoisting, scopes, modules, `children()` and `$children`, `for` and `intersection_for`, `if`, `include` and `use` semantics, `!` and `*` | `sampo3d-scad/src/eval/stmt.rs` | Fixtures 02, 03, 04, 05, 09, 10, 11, 12, 13, 14 | A, after S1.6a |
| S1.6c | **Limits, cancellation, errors:** `Limits`, `LimitKind`, `Run`, the cancel poll, `ScadError`, traces, the containment modes; the engine thread and the stack measurement | `sampo3d-scad/src/{limits,diag,engine}.rs` | Each limit hit by a test file; a cancel within 50 ms; scadqr's peak depth recorded; the stack test at the depth cap natively and on WASI | A, after S1.6b |
| S1.7 | **Built-in functions:** math through `sampo3d_csg::math`; `len`, `concat`, `lookup`, `search`; `str`, `chr`, `ord`; the type tests; `version`; `rands` (MT19937 and `generate_canonical`, from their published descriptions) | `sampo3d-scad/src/builtins/functions/*.rs` | Fixtures 16–20; probes `powers` and `rands` (seeds 1.5 and over 2^32 stay known differences until probed) | B, after S1.6a |

### W2: the tree and geometry
| # | Piece | Files | Acceptance | Lane, after |
|---|---|---|---|---|
| S1.8 | **Tree and builder:** `Node` with named types, color and modifier nodes; canonical hashing; the LRU cache; `Parts` with colors; cancellation | `sampo3d-csg/src/{node,hash,cache,build}.rs` | Hash tests (−0 and 0 the same key, NaNs one key, stable across runs and platforms); cache hits on a second build; a cancel stops the build | B, after S1.2 |
| S1.9 | **Geometry additions, part 1:** `transform` with `Affine3` (from the spike), `Shape::transform`, `resize`, `offset_with`, `revolve_from`, `hull_points` | `sampo3d-geometry/src/{solid,shape}.rs`, `tests/ops.rs` | Unit tests for each; fixtures 23, 30, 33–36 through S1.11 | B, after S1.8 and #40's `error.rs` |
| S1.10 | **Geometry additions, part 2:** `sphere_rings`, `from_polyhedron` (`f64`, with repairs), `minkowski_all` (convex fast path, the general sum, cancellation), export and measure by vertex index | `sampo3d-geometry/src/{solid,shape}.rs`, `tests/degenerate.rs`, `sampo3d-mesh` measure | Fixtures 26, 28, 32; threads-scad's bolt; Gridfinity's edge-touching bin measures as one piece; the degenerate corpus grows (AD-9) | B, after S1.9 |
| S1.11 | **Built-in modules:** primitives, transforms, booleans, `hull`, `minkowski`, both extrusions (twist and the slice-count rule), `offset`, `resize`, `color`, the modifiers, `render`, the fragment rules, `$t`, `$preview`, mixing 2D and 3D | `sampo3d-scad/src/builtins/modules/*.rs` | Fixtures 21–23 and 25–44 within tolerance; twisted `linear_extrude` within 0.1% (fixture 29's vertex counts settle the slices) | A, after S1.6c, S1.8 and S1.10 |
| S1.12 | **Text:** Liberation Sans, the size mode, flattening by fragments | `third_party/fonts/`, `rust/NOTICE.md`, `sampo3d-text`, `sampo3d-scad/src/builtins/modules/text.rs` | Fixture 24 within tolerance; YAPP's box | B, after S1.11's module table exists |

### W3: CI, fuzzing, exit
| # | Piece | Files | Acceptance | Lane, after |
|---|---|---|---|---|
| S1.13 | **CI:** the conformance job (§8); the new crates in `WASM_CRATES`, the isolated builds and the dependency check; the corpus fetch cached | `.github/workflows/rust.yml` | Green on `feat/scad-s1`; the cross-platform transcript diff runs | A, after S1.11 |
| S1.14 | **Fuzzing the evaluator:** a `scad_eval` target under small limits (10^6 steps, depth 200, lists of 10^5); committed reproducers in `rust/fuzz/regressions/scad_*/`, replayed as normal tests; the two-minute parser run on every PR, ten minutes for each target weekly | `rust/fuzz/**`, `rust.yml`'s fuzz jobs | 10 minutes with no crash or hang; every crash found is a committed reproducer plus a fix | B, after S1.6c |
| S1.15 | **Exit and docs pass:** the exit checks below; a timing table against the oracle; the generated support matrix replacing forge's hand-kept one; `docs/scad/*` updated; a draft VK decision for the SCAD crates | `docs/scad/*`, `docs/decisions.md`, `docs/README.md` | §8's exit list, checked by the verifier on the combined branch | after everything |
| S1.16 | **Optional: the fork as a black-box second oracle:** a CI job that builds `h3ckman/openrscad` at a pinned commit and records its outputs for the same files, for triage only | `.github/workflows/scad-oracle.yml` | Outputs as an artifact; nobody reads its code; it isn't on the exit path | spare slot; else S2 |

**Waves and order:**
- **W0:** about a day.
- **W1:** lane A runs S1.1, S1.4, S1.5, S1.6a, S1.6b and S1.6c; lane B runs S1.2, S1.3 and S1.7.
- **W2:** lane B runs S1.8, S1.9, S1.10 and S1.12; lane A runs S1.11 once S1.10 lands.
- **W3:** S1.13 and S1.14 together, then S1.15.
- **Retros** after W1, W2 and W3 (§4).
- **Refresh points:** each piece ends committed, pushed and reviewed, and the manager checks the conformance runner's pass count. The count should only rise.

## 8. Conformance, CI and S1's exit
- **The runner** (S1.3) is the progress bar:
  - it reads the oracle's committed expectations one file at a time;
  - it renders with our engine, `Strict` mode;
  - it compares `ECHO` lines exactly, warnings by count and kind (question 3), and measures against §4: volume, surface, bounds and pieces, with watertightness reported apart (S0's edge-touching finding);
  - it writes `results.json`;
  - the support matrix is generated from `compat.toml` plus the results (AD-10), and its first line says it's generated.
- **Known differences** are explicit and reviewed. The runner fails on an unlisted difference, and on a listed one that now passes. The first entries:
  - `version()`: AD-5 reports 2021.01 where the oracle prints `[2026, 11]`;
  - `exp(1)` and `pow(10, 23)` under the rerun rule;
  - `rands` with seed 1.5 or a seed over 2^32;
  - any file S1 hasn't reached yet, by phase.
- **The rerun rule:** a differing `ECHO` line is rerun with the `scad_platform_math` build on Linux (glibc). If that matches the oracle, the line counts as a math-library difference and is tallied, not failed.
- **Jobs:**
  - **Linux:** the full runner on fixtures, probes and the corpus (fetched by `scripts/scad-oracle-fetch.py`, cached by the manifest's SHA-256), run twice, with the `ECHO` transcripts kept as an artifact.
  - **macOS:** one step in the existing `apple` job (macOS CI is scarce): the runner on the marble-run look-alike and the five models, run twice.
  - **WASM:** the runner as a `wasm32-wasip1` test under Wasmtime, with `--dir` for `spec/scad` and the corpus cache, run twice.
  - **A final job** compares the transcripts and piece counts across all six runs.
- **S1 is done when:**
  1. the marble-run look-alike (fixture 45) and the five models are within §4's tolerances on macOS and Linux;
  2. every corpus file gives identical `ECHO` lines and piece counts on macOS, Linux and WASM over two runs, with known differences only as listed;
  3. `scad_parse` has run at least an hour in total with no crash, and runs on every PR and weekly;
  4. every S1 crate builds alone, natively and for WASM, and the syntax crate's dependency check passes;
  5. no named exception was added for an S1 crate, and the gates of Step 0 pass;
  6. the clean-room log holds an attestation for every author of S1 code, and source rows for what they used.

  The real `marble-run.scad` is checked locally only (decision 12), never in CI.

## 9. The clean room in practice
- **Every brief carries this rule, word for word:** "Never read OpenSCAD's source code or tests, code quoted from them, or OpenRSCAD's code. Don't use your memory of them. When unsure how OpenSCAD behaves, add a probe or fixture under `spec/scad/` and let the oracle answer. Log every source you use in `docs/scad/clean-room-log.md`, and attest there before your first change."
- **What engineers may read:**
  - the OpenSCAD manual and cheat sheet, for behavior, restated in our own words;
  - the oracle's outputs (`spec/scad/expectations/`, the oracle job's artifacts);
  - S0's docs;
  - this plan;
  - the spike's code, which is ours (see the gap on its attestation);
  - manifold-rust, our crates, and the references in Appendix A;
  - the published MT19937 paper and the C++ standard's description of `generate_canonical`.
- **What they may not read:**
  - OpenSCAD's repository, apart from the CC0 `examples/` the corpus names;
  - OpenRSCAD's code;
  - openscad-rs;
  - GPL, AGPL and NonCommercial engines;
  - the design review's working notes. Its ideas reach engineers only as restated in §2.
- **No docs lookups for OpenSCAD:** briefs forbid the `docs-lookup` skill and Context7 for OpenSCAD topics, since they can return quoted source. Manual pages are fetched by their own URLs.
- **The log:** each engineer adds an attestation row before their first change, and source rows as they go. The PR body lists its sources and links the rows.
- **Review:** the checklist's third item (§4); the manager's provenance skim before merging; and the slip procedure in `docs/scad/clean-room.md` (stop, revert, rewrite by another author, tell Alex the same day).

## 10. What could go wrong, and how we'd find out early
| Risk | Early signal | Fallback |
|---|---|---|
| Deep recursion overflows WASM's or iOS's stack before the depth limit | S1.6c's stack measurement; scadqr's peak depth | A lower depth cap on WASM, reported as a limit; option B of §5.4 (3–5 days) if the cap falls under 2,000 |
| The arena's memory grows on long loops | S1.5's leak test, and a 10^6-iteration loop test under the memory estimate | Reuse frames for scopes that capture nothing (already the design); cap with `LimitKind::Memory` |
| Last-bit math differences change control flow (`floor`, ranges, `==`), not just digits | Transcripts that differ in length, not only in last digits | The rerun rule tallies them; if one breaks a corpus model, a probe and a targeted fix in `math` |
| The general Minkowski sum is too slow for Round-Anything or YAPP | S1.10's timing against the oracle's `render_seconds` | The convex fast path first; decomposition later. §4's speed budgets are S2's, so S1 only records the time |
| Text sizing can't be fitted to fixture 24 | S1.12's first fit | Question 5 |
| A twisted `linear_extrude`'s slice rule stays unclear | Fixture 29's vertex counts | A probe sweeping `twist` and `slices`, one oracle round trip |
| manifold-rust's types aren't `Send`, so the cache can't be shared | S1.8's first test | A cache per thread; the engine stays `Sendable` from Swift through a lock |
| The new lints flood existing crates and stall Step 0 | P0.2's first `cargo clippy` count | The named exceptions with `reason = "sampo3d#40"`, never weaker lints |
| Oracle round trips slow pieces down: every new probe needs a PR touching `spec/scad` and a CI run | Pieces waiting on the oracle | Batch probes: each wave's first piece adds the probes its wave will need |
| A clean-room slip | Review finds an untraceable constant or name | §9's procedure; the piece is rewritten by another author |

## 11. Estimate
- **Engineer-days, building on the spike:**
  - Step 0: 1–1.5;
  - W1: 8–10;
  - W2: 4.5–7;
  - W3: 1.5–2.5;
  - the review and fix loop: 10–15% more.
- **In total, 14–21 engineer-days, most likely about 16.**
- **Calendar:** with two lanes, about 9–12 working days, plus oracle round trips and macOS CI waits.
- **Why it's above the spike's 5–8:**
  - the spike's figure was to finish its own code as written;
  - this plan reworks the value model, adds the resolver, the limits, the error model, the cache and the comment table;
  - it brings every crate under the new lints, and adds CI on three platforms;
  - the reviewer called the earlier estimates optimistic.
- **What moves it:**
  - the stack measurement (option B adds 3–5 days);
  - text fitting (1–2 days);
  - Minkowski's speed;
  - how many oracle round trips the probes need;
  - Step 0's exception count.
- **A re-estimate after W1,** when the evaluator's shape is known.

## 12. Questions for Alex
1. **Does the resolver, with the include graph and the symbol index, move into `sampo3d-scad-syntax`?** That changes AD-2's wording, not its intent. *Recommendation: yes.* It keeps the web editor free of the evaluator, which is AD-2's own reason for splitting the crates.
2. **When a file has an error, should the editor show what it could build?** The engine supports both behaviors. *Recommendation:* conformance and export stop at the first error, as OpenSCAD does. The editor's preview keeps rendering the other top-level statements and marks the result partial.
3. **Should our warnings use OpenSCAD's wording?** *Recommendation: no, our own words.* The runner compares warnings by kind, count and place. Copying message text adds clean-room exposure for little gain.
4. **Who approves the rulebook changes in Step 0 and the retros?** *Recommendation:* the director approves them, and Alex gets a short summary in each wave's report, since the gates, not people, enforce them.
5. **If text sizing runs more than two days over, may S1 close with text moved to S2?** YAPP would then be checked on a variant without text. *Recommendation: no deferral within that margin; past it, ask again with the numbers.*
6. **Is the estimate accepted?** 14–21 engineer-days, against the spike's 5–8. *Recommendation:* accept it as a range, with a checkpoint after W1.

## 13. Gaps
- **The spike's attestation:** I couldn't confirm that the spike's author has an attestation row in the clean-room log. The log on `feat/scad-s0` holds only S0's engineer. P0.0 adds the row, or the spike's code isn't reused.
- **Not read directly:** the forge plan, the support matrix, the dimforge research and D-69 were read through a web summary, not from git: the architect's shell can't run `git show` in forge. Numbers quoted here should be checked against forge `docs/plans/scad-engine.md` before briefs go out.
- **Clippy 1.85:** that each lint and `clippy.toml` key in §3 exists in Clippy 1.85, `allow-panic-in-tests` especially, is unverified. P0.2 checks them.
- **`missing_panics_doc`:** whether it fires on an invariant `expect`. If it does, those functions get a `# Panics` section saying it can't happen and why.
- **`std` trig in the geometry core:** whether `sampo3d-geometry`, `sampo3d-mesh` and `sampo3d-text` call `f64` trig on the SCAD path is uncounted. P0.2 counts them; each becomes a #40 exception or a fix.
- **Stack use:** the WASM stack size, and the bytes per evaluation level, are unmeasured. S1.6c measures them, and the pick in §5.4 can change on that number.
- **`Send` in the kernel:** whether manifold-rust's `Manifold` is `Send` is unchecked (S1.8).
- **What would change my picks:**
  - a WASM stack measurement under depth 2,000 (§5.4 goes to option B);
  - a formatter design that needs node-attached comments (§5.7 goes to a lossless tree);
  - Alex keeping the resolver in `sampo3d-scad` (S1.4 moves crates, and the editor at S3 links the evaluator).

## Appendix A: Rust guidance for every S1 brief
Paste this section into each S1 engineer's brief as it is.

> **The bar.** Your Rust follows Sampo3D's rulebook, `docs/conventions/rust.md` (cite rules as RUST-n), and this plan, `docs/plans/scad-s1.md`, with the umbrella plan's AD-1 to AD-10 (forge `docs/plans/scad-engine.md`). When a rule doesn't settle a question, follow these, in order. Read them for style and reasons only; copying code from any of them still goes through forge D-23.
> 1. Official docs: the [Rust Style Guide](https://doc.rust-lang.org/style-guide/); Cargo on [workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html), [features](https://doc.rust-lang.org/cargo/reference/features.html) and [profiles](https://doc.rust-lang.org/cargo/reference/profiles.html); [Clippy](https://doc.rust-lang.org/clippy/) and its [configuration](https://doc.rust-lang.org/clippy/lint_configuration.html); rustc's [allowed-by-default lints](https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html); [rustdoc's lints](https://doc.rust-lang.org/rustdoc/lints.html); the Nomicon on [FFI and unwinding](https://doc.rust-lang.org/nomicon/ffi.html); [f64](https://doc.rust-lang.org/std/primitive.f64.html) and [HashMap](https://doc.rust-lang.org/std/collections/struct.HashMap.html) on precision and order; [WASM panics](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html).
> 2. The [Rust API Guidelines checklist](https://rust-lang.github.io/api-guidelines/checklist.html), above all C-GOOD-ERR, C-SEND-SYNC, C-FAILURE, C-CRATE-DOC, C-EXAMPLE, C-QUESTION-MARK, C-VALIDATE, C-DEBUG, C-NEWTYPE, C-CUSTOM-TYPE and C-STRUCT-PRIVATE.
> 3. [rust-analyzer's style guide](https://rust-analyzer.github.io/book/contributing/style.html), for preconditions, allocations, imports and dependencies. It's written for an application: ignore its "no public API" rule.
> 4. [Effective Rust](https://effective-rust.com/) (Drysdale), for the reasons behind types, traits, dependencies and tooling.
> 5. [Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html) (matklad): a flat `crates/` folder, each folder named exactly like its crate.
> 6. [rust-analyzer's architecture](https://rust-analyzer.github.io/book/contributing/architecture.html): parser, then syntax tree, then semantics, each crate an API boundary. Parsing never fails: it returns the tree and its errors.
> 7. [Rhai](https://github.com/rhaiscript/rhai): an embedded tree-walking interpreter with limits on call depth, operations and sizes. Any panic is a bug.
> 8. [ripgrep](https://github.com/BurntSushi/ripgrep): clean crates and error handling.
>
> **The gates CI enforces.** Run them before you push:
> - `cargo fmt --all --check`, with rustfmt's defaults as they are;
> - `cargo clippy --workspace --all-targets --locked -- -D warnings`;
> - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`;
> - `cargo test --workspace --locked`;
> - your crate alone: `cargo build -p <crate> --locked`, natively and with `--target wasm32-unknown-unknown`.
>
> The workspace denies:
> - `missing_docs` and `unsafe_code`;
> - `clippy::unwrap_used`, `panic`, `todo`, `unimplemented` and `dbg_macro` outside tests;
> - `undocumented_unsafe_blocks`;
> - `allow_attributes_without_reason`;
> - `missing_errors_doc` and `missing_panics_doc`;
> - the methods and types `rust/clippy.toml` bans.
>
> Never weaken a gate. An `#[allow(…)]` needs `reason = "…"` and is for one item, with the reason in the PR.
>
> **Errors and panics:**
> - library errors are a `thiserror` enum that implements `std::error::Error` and is `Send + Sync + 'static`, never `anyhow` (binaries and tests may use it);
> - messages are lowercase with no trailing period;
> - public fallible functions document `# Errors`, and anything that can panic documents `# Panics`;
> - bad input never panics: it's an error, a finding or a diagnostic;
> - `expect` only for an invariant the code guarantees, with the invariant as its message;
> - on WASM a panic aborts and can't be caught, so the evaluator stops through its limits (depth, steps, list and string size, memory, triangles) before anything can panic;
> - a C or UniFFI boundary (S2) runs every call inside `catch_unwind`, and release keeps `panic = "unwind"`.
>
> **Numbers and order (the SCAD rules, AD-4 and AD-5):**
> - transcendental math goes only through `sampo3d_csg::math`, which uses `libm` and copies OpenSCAD's degree handling as S0's probe found it: the exact table, the folds, the π/180 constant, snapped inverses, and the signs of zero;
> - never `f64::sin` and its kin, `to_radians`, `f64::min` or `f64::max` (the ban list enforces this);
> - no `HashMap` or `HashSet` iteration may reach output: use `IndexMap` or `BTreeMap`;
> - keys canonicalize −0 to 0 and every NaN to one NaN;
> - integer counts and indexes made from numbers go through the checked conversion helper and `checked_*` arithmetic, since release builds don't check overflow;
> - no `std::time::Instant` in the SCAD crates: the host owns wall time.
>
> **Types and crates:**
> - crate boundaries take plain arrays wrapped in the named types `Point2`, `Point3`, `Size2`, `Size3` and `Affine3` (3×4, rows);
> - glam only inside a crate, with its `libm` feature on;
> - manifold-rust's types stay inside `sampo3d-geometry`;
> - everything is `pub(crate)` by default, with nothing public just for a test;
> - `sampo3d-scad-syntax` depends on no geometry, which a CI check enforces;
> - Cargo features only add things: behavior switches for tests are `--cfg` flags, never features;
> - new dependencies are checked against forge D-23 and listed in `rust/NOTICE.md`;
> - every source file starts with its SPDX line.
>
> **Tests:**
> - test first where the behavior is pinned by a fixture or probe;
> - expected values come from the oracle (`spec/scad/expectations/`) or from first principles, never from memory;
> - test names a non-Rust reader understands ("`sin(90)` is exactly 1");
> - rustdoc examples run as tests;
> - a fuzz crash becomes a committed reproducer plus a fix;
> - American English in names, comments and docs (color, behavior).
>
> **The clean room:**
> - never read OpenSCAD's source or tests, code quoted from them, or OpenRSCAD's code, and don't recall them;
> - no `docs-lookup` or Context7 for OpenSCAD;
> - log your sources and your attestation in `docs/scad/clean-room-log.md`;
> - every constant or special case cites a probe, fixture or manual page.
>
> **Your PR:**
> - signed off (DCO), no Claude attribution, a release note, and `Refs` the issue;
> - says how it was checked, its sources, and what's not done;
> - an independent reviewer checks it at its SHA against this appendix.
