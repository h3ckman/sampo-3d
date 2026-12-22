# Plan: SCAD S1, our own OpenSCAD-language engine ([h3ckman/sampo-3d#44](https://github.com/h3ckman/sampo-3d/issues/44); effort [#38](https://github.com/h3ckman/sampo-3d/issues/38))

**Status:** approved (Alex, 2026-12-19); revised for landing on `main` (Manager · AI models, 2026-12-21) · **Updated:** 2026-12-21

**Goal:** S1 of forge `docs/plans/scad-engine.md` (forge D-69): three crates, `sampo3d-scad-syntax`, `sampo3d-csg` and `sampo3d-scad`, plus the geometry additions and a test CLI. They read any `.scad` file, evaluate it, and build it on the geometry core within §4's tolerances of OpenSCAD 2026.11. They're built on the spike's design, reworked to the Rust rulebook, and checked against it the whole way (Alex, 2026-12-19: "Plan A, our own, building on the spike but constantly checking conventions, improving rust rules").

**What this plan changes** (decided by Alex, 2026-12-19; forge's side is carried by [forge#265](https://github.com/h3ckman/forge/issues/265), in a forge session):
- **AD-2:** the resolver, the include graph and the symbol index live in `sampo3d-scad-syntax`, not `sampo3d-scad`. That way an editor or the web never carries the evaluator.
- **AD-3's Rust signatures:** the engine takes a `SourceSet` and its `Resolved`, not a `Parse` (§6).
- **D-69's record:** S0 settled A over C1. The fork stays only as a black-box second oracle.
- **The umbrella plan's edits:**
  - AD-6: wall time is the host's, and depth is measured per platform;
  - §4: a known-differences file;
  - S1's exit: a number on fuzzing;
  - decision 7: Liberation Sans first;
  - AD-2: as above.
- **The rulebook:** Step 0 adopts the accepted rule texts of [`scad-s1-suggestions.md`](scad-s1-suggestions.md) §1 in [`../conventions/rust.md`](../conventions/rust.md).

**Where it lands:**
- S0 (PR #41) merges into `main` first; it carries `main` as of 2026-12-21. This plan merges into `main` through its own PR (#43).
- **Each Step 0 piece and each S1 piece is its own PR into `main`,** cut from `main` (Manager · AI models, 2026-12-21). There's no `feat/scad-s1` integration branch.
- Each PR merges into `main` on Alex's yes, after the manager's review.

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
  - AD-3: the Rust API;
  - AD-4: the CSG tree, hashing, the cache, named types and `indexmap` order;
  - AD-5: `libm`, degree trig, the fragment rules;
  - AD-6: the limits and paths;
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
- **S0's findings** (`docs/scad/oracle.md`, `docs/scad/geometry-additions.md`):
  - copy OpenSCAD's degree handling exactly: the exact table at multiples of 30° and 45°, the folds, the constants π/180 and 180/π, snapped inverses, and the signs of zero;
  - use `libm` for everything else;
  - copy the `echo` number format;
  - `rands` is MT19937 with the C++ standard's `generate_canonical`;
  - ranges compute `start + i × step`, with a tolerance at the end;
  - solids may touch along an edge.
- **The style bar:** the rulebook, with its references and the official docs (Appendix A). Each design choice below names the guidance it rests on.
- **S1 doesn't include `sampo3d-scad-ffi`:** that's S2. S1 keeps the Rust API ready for a thin FFI.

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
| Geometry | `Solid::transform`, `triangles_f64`, `offset_segments` | Polyhedron positions go through `f32`; two concave `minkowski` children refused | S0's additions, with `f64` polyhedra and the general Minkowski sum |
| Results | Bolt matches to 7.4e-8 in volume; 6/6 corpus files; 43/46 fixtures; 340/371 probe lines | `text` missing; twisted `linear_extrude` 1.1% low; `rands` not identified then (S0 has since found it) | Each gap becomes a piece with its fixture. The spike's counts are the floor (§7, §8) |

**From the design review, take these ideas,** restated in our words. Nobody writing S1 reads the fork's code (§9):
- an injected file resolver;
- errors contained per top-level statement;
- a compatibility manifest that generates the support matrix;
- oracle-golden harnesses;
- color and modifier nodes with preview and final modes;
- a symbol index;
- fuzzing in CI, with committed reproducers;
- an arena for closures;
- spans on arguments and list elements.

## 3. Step 0: conventions first
Nothing in S1's crates lands until Step 0 has merged into `main`. The crates are then born under the gates.

Step 0 doesn't wait on the family's toolchain bump: it landed as Rust 1.100.1 in #50 (2026-12-20), so P0.2's lints are written once, against Clippy 1.100.

| # | Piece | Files | Done when |
|---|---|---|---|
| P0.0 | **S0, brought up to `main` (merged, not rebased) with the rename, merged through #41.** `viewportkit-scad-oracle` becomes `sampo3d-scad-oracle`, and the oracle becomes the `scad-oracle` job in `ci.yml`. Adds the spike author's attestation and source rows to the clean-room log, copied from `spike/scad-own` (`2764b72`) | S0's files, `docs/scad/clean-room-log.md`, `.github/workflows/ci.yml` | #41 merged; the expectations check passes; the spike's rows logged, or the spike's code isn't reused |
| P0.1 | **The rulebook update:** the accepted texts of the suggestions file's §1 (RUST-3 to `#[expect]`, the references reordered, RUST-4, 5, 6, 8 and 9 reworded, new rules 12–17, `unreachable_pub`) | `docs/conventions/rust.md`, `../CONVENTIONS.md`'s table if a prefix changes | The docs check passes |
| P0.2 | **The machine checks, and converting what they ban:** the workspace lints, `rust/clippy.toml`, `rust/deny.toml`, every existing banned use converted, the `#![expect]` ratchet for #40, and the CI steps below | `rust/Cargo.toml`, `rust/clippy.toml`, `rust/deny.toml`, the converted files, crate roots, `.github/workflows/ci.yml` (its `rust` job) | Clippy, `cargo doc`, `cargo deny` and the greps pass on the PR's branch. The PR body shows each new gate failing on a local scratch change (no push to test CI), and lists every snapshot or vector that moved, with its reason |
| P0.3 | **manifold-rust at `6cf9935`** (from `8eb0202`): exact `sind`/`cosd` for huge angles, and `CancelToken::from_flag`, so a cancel reaches inside one boolean. The pin moved in #50; what's left is `sampo3d-geometry` cancelling through `CancelToken::from_flag` | `sampo3d-geometry` where it cancels | Geometry and generator tests pass; the catalog's vectors pass natively and on WASI; the license is unchanged (Apache-2.0) |
| P0.4 | **Geometry stops depending on generators, and #40's `error.rs` move:**<br>- `CancelFlag` moves into `sampo3d-geometry`, and `sampo3d-generators` re-exports it, so the generators' public API, the FFI and Swift don't change;<br>- the generators implement the conversion from `GeometryError`;<br>- `GeometryError` moves to `thiserror` | `sampo3d-geometry/{Cargo.toml,src/lib.rs,src/error.rs}`, `sampo3d-generators/src/{lib,context}.rs` | `cargo tree -p sampo3d-geometry` has no `sampo3d-generators`; every test and vector passes; the committed Swift bindings are unchanged |

**The lints P0.2 sets** (the engineer checks each name against Clippy 1.100, the toolchain's):
- **`[workspace.lints.rust]`:** `missing_docs`, `unsafe_code`, `unsafe_op_in_unsafe_fn` and `unreachable_pub`, all `deny`. `unreachable_pub` is first measured; if it's noisy, it starts as a #40 expectation (suggestions §1.6).
- **`[workspace.lints.clippy]`, all `deny`:** `undocumented_unsafe_blocks`, `unwrap_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `allow_attributes`, `allow_attributes_without_reason`, `missing_errors_doc`, `missing_panics_doc`, `disallowed_methods` and `disallowed_types`. These are individual lints; the `restriction` group stays off (Clippy's docs).
- **`needless_range_loop = "allow"`** stays, with a comment saying why: Cargo's lint table can't carry a `reason`.
- **`rust/clippy.toml`,** one file for the workspace. Clippy stops at the first `clippy.toml` it finds walking up from a crate (Clippy's configuration docs). It holds:
  - `msrv = "1.100"`, and `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests` and `allow-dbg-in-tests`, each where 1.100 has it;
  - **`disallowed-methods`,** each with a `reason`: on both `f64` and `f32`, `sin`, `cos`, `tan`, `sin_cos`, `asin`, `acos`, `atan`, `atan2`, `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log`, `log2`, `log10`, `powf`, `powi`, `cbrt`, `hypot`, the hyperbolic functions, `to_radians` and `to_degrees`. Their precision "varies by platform" (the f64 docs).
  - **`disallowed-types`:** `std::collections::HashMap` and `HashSet`, whose iteration order is arbitrary.
  - **Not banned:**
    - `f64::min` and `f64::max` (Manager · Generators' ruling, 2026-12-19, not Alex's: too noisy for the gain). S1.7 tests SCAD's own `min()` and `max()` on ±0 against the probe instead.
    - `Instant` (see the CI greps below).
- **The bans hold everywhere, with no exceptions** (Alex, 2026-12-19). P0.2 converts every existing use, and counts them exactly first:
  - **std math,** about 20 calls: `sampo3d-render` (`geometry.rs`, the G-code layer), `sampo3d-catalog` (`text.rs`), `sampo3d-geometry` (`lib.rs`), `sampo3d-formats` (`lib.rs`), and tests. Non-SCAD crates call `libm` directly; the SCAD crates call only `sampo3d_csg::math`.
  - **`HashMap` and `HashSet`,** about 15 uses: `sampo3d-mesh`, and the OBJ, PLY, glTF and 3MF readers in `sampo3d-formats`, and tests. They become `IndexMap`/`IndexSet` or `BTreeMap`/`BTreeSet`.
  - **A snapshot or vector that moves by a last bit** is reviewed and its new value committed. Tolerances are never loosened.
- **The `#![expect]` ratchet for #40:** each existing crate that breaks a new docs or panics lint gets one crate-level `#![expect(…, reason = "sampo3d#40: …")]`. When #40 fixes the crate, the expectation goes unfulfilled and CI fails until it's removed, so the list only shrinks. Known so far: `missing_docs` in `sampo3d-generators` and `sampo3d-render`; P0.2 lists the rest.
- **Not debt:** the `-ffi` crates and `sampo3d-render`'s C API keep a permanent, named `#![expect(unsafe_code, reason = "…")]`, as the new RUST-8 says.
- **CI steps added to `ci.yml`'s `rust` job** (not to `scripts/check.sh`, which is a kit file):
  1. `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` on Linux.
  2. **Each crate alone:** `cargo build -p <crate> --locked`, natively and for `wasm32-unknown-unknown`, for every crate in `WASM_CRATES` (AD-9).
  3. **The syntax crate has no geometry:** `cargo tree -p sampo3d-scad-syntax -e normal,build` lists no `sampo3d-geometry`, `sampo3d-csg` or `manifold-rust`. Until the crate exists, the step passes and says so.
  4. **Two greps:**
     - `libm::` appears in no SCAD crate outside `sampo3d-csg/src/math.rs`;
     - no `Instant` or `SystemTime` appears in the `src/` of any crate in `WASM_CRATES`, so libraries have no clock. Tests, binaries and the generators FFI's self-test may time themselves.
  5. **`cargo deny check licenses bans`,** with `rust/deny.toml`. Its allow-list comes from reading forge D-23 itself.

**Rules per S1 crate** (Appendix A has the full bar):

| Crate | `unsafe` | Determinism | Errors | Builds | Notes |
|---|---|---|---|---|---|
| `sampo3d-scad-syntax` | denied | no math beyond parsing numbers (`str::parse`, correctly rounded) | `SyntaxError` kinds as data: parsing never fails (RUST-7) | alone, native and WASM | no geometry (CI); fuzzed |
| `sampo3d-csg` | denied | owns `math`, the SCAD crates' only `libm` caller; `indexmap` order; canonical keys | `thiserror` `BuildError`, `Send + Sync + 'static` | alone, native and WASM | manifold-rust's types never appear |
| `sampo3d-scad` | denied | math only through `sampo3d_csg::math`; no clock | `thiserror` `ScadError` with kinds and traces | alone, native and WASM | checked counts (rule 15); limits instead of `catch_unwind` (rule 13) |
| `sampo3d-geometry` (additions) | denied | `libm` directly; rotations from the kernel's `sind`/`cosd` | `GeometryError` (`thiserror` after P0.4) | in `WASM_CRATES` | named types in new signatures (rule 17) |
| `sampo3d-scad-oracle` (tools) | denied | as the engine | a binary: `anyhow` allowed | native only | never shipped |
| `sampo3d-scad-ffi` (S2) | expected by name | none of its own | UniFFI errors from `thiserror` | iOS, macOS | `catch_unwind` round every call (rule 12) |

## 4. Checking conventions all the time
Light enough to run on every piece:
- **The gates do most of it.** From Step 0, the following fail CI, so nobody has to remember them:
  - format, and Clippy with the lints above;
  - `cargo doc` and `cargo deny`;
  - the isolated builds, the dependency check and the greps;
  - the conformance runner (§8) and fuzzing.
- **A design sketch before the three riskiest pieces.** For S1.4, S1.5 and S1.6c, the engineer posts a one-page sketch of types and invariants on #44, and a reviewer answers before code starts.
- **One reviewer per piece, at the piece's SHA.** A Reviewer session, never the author's, reads the diff against the checklist below and posts "ok" or numbered must-fixes as a GitHub review at that SHA.
  - **Each must-fix starts with its source:** "RUST-n:", "AD-n:", "clean room:" or "taste:".
  - The manager skims provenance (the log rows, the cited fixtures and probes) before merging, since AI wrote most of every piece.
- **The reviewer's checklist** (the brief links Appendix A):
  1. **What Clippy can't see:**
     - RUST-5's error wording and bounds;
     - RUST-11, `pub(crate)` by default (C-STRUCT-PRIVATE);
     - named types at boundaries (rule 17, C-NEWTYPE);
     - checked counts (rule 15);
     - features only add things (rule 16);
     - no needless allocation in hot loops (rust-analyzer's style guide).
  2. **The architecture:**
     - no kernel calls during evaluation (AD-4);
     - `indexmap` order wherever output is built;
     - limits reached before any panic (rule 13, Rhai's model);
     - `# Errors` on every fallible public item (C-FAILURE).
  3. **The clean room** (`docs/scad/clean-room.md`, "Reviewing SCAD code"):
     - every magic number or special case cites a probe, a fixture or a manual page;
     - the log rows exist;
     - expected values come from the oracle or from first principles.
  4. **Tests:** the piece's acceptance list, run as stated, with test names a non-Rust reader understands (AD-9).
- **A short rulebook retro after each wave** (W0 to W3):
  - **Who:** the effort's manager.
  - **What:**
    - a comment of at most 20 lines on #44, counting the wave's must-fixes by their source tag;
    - for any kind of finding seen twice, a proposed lint or rule;
    - one PR to `docs/conventions/rust.md` if a rule changes.
  - **Who approves:** the director or the effort's parent, without Alex, who gets a summary in the wave's report (Alex, 2026-12-19).

## 5. Architecture
For each part: what the spike has, what changes, and why.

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
  - *Owns:* `sampo3d_csg::math`.
  - *Depends on:* `sampo3d-geometry` and `libm`.
- **`sampo3d-scad`:**
  - *Consumes:* a `SourceSet` with its `Resolved`, the values, a `Run` (mode, `$t`, limits, cancel flag) and the `Context`.
  - *Produces:* `Evaluated`: the `Node`, the messages in order (`ECHO`, warnings, each with its trace), and an optional `ScadError`.
  - *Also:* `Engine::render`, which evaluates and then builds (AD-3).
- **Why these lines:**
  - parser → syntax tree → semantics, each crate an API boundary (rust-analyzer's architecture);
  - a flat `crates/` folder (matklad, RUST-10);
  - the syntax crate alone serves editors and the web (AD-2, decided).

### 5.2 The resolver (in the syntax crate, decided)
- **What it does,** after parsing and before evaluation:
  - interns every name to a `Symbol(u32)`;
  - builds the scope tree;
  - gives each plain variable a `(depth, slot)`, with hoisting applied: the last assignment's value sits at the first one's position (fixture 02);
  - binds each function and module call to a definition, lexically or through `use`;
  - marks the scopes in which a function literal captures anything.
- **`$` variables stay dynamic:** looked up by symbol through callers.
- **An unresolved name** is marked, and the evaluator warns only when it evaluates it, as the oracle does (fixture 03).
- **The symbol index** is a by-product: definitions, references and scopes, with spans, for the editor.
- **The include graph** keeps AD-6's rules: beside the file first, then each library root; `..` can't leave a root; depth 64. It's keyed by statement ids, not addresses.
- **Why:**
  - array indexes instead of string comparisons (the review);
  - the evaluator stops borrowing the tree;
  - resolving, like parsing, never fails: it records (rust-analyzer's architecture).

### 5.3 Values: three options
| Option | How | Cost | Rules out |
|---|---|---|---|
| **A. A per-run arena** (recommended) | `Value` owns its data: `Rc<str>`, `Rc<[Value]>`, `Range`, `Function(Rc<Closure>)`. A closure holds the function literal's id and an `EnvId` into a per-run frame arena. Frames for scopes the resolver marked as capturing live in the arena until the run ends; every other frame is pushed and popped on a stack | About a day; the frame-reuse rule needs tests | Nothing: closures that outlive their call (BOSL2 returns them) work. The arena counts toward the memory limit |
| B. `Rc` frames, `Weak` back-references | As the spike, but frames refer to closures through `Weak` | Small | A closure returned from a function loses its frame when the call ends |
| C. `Rc` frames, accept the leaks | As the spike | None now | An engine that lives across many renders (the editor at S3) grows with each one |

**Recommendation: A.** It's the only option without a correctness or memory hole, and the resolver gives us the capture marks for free. In Rhai's model, too, the engine owns what a run allocates, and the limits bound it.

### 5.4 The evaluator: recursion and limits
| Option | How | Cost | Risk |
|---|---|---|---|
| **A. Recursive, with a measured stack** (recommended) | The spike's walker. **Natively,** `Engine::render` runs it on a thread it spawns, with a fixed stack (256 MB reserved). **On WASM, which has no threads,** it runs on the caller's stack, sized at link time. The depth limit is the smaller of AD-6's 10,000 and the stack divided by the bytes one level uses, measured per platform | Small: the spike works this way | A deep file may hit WASM's measured cap before 10,000 |
| B. An explicit stack | Evaluation state on the heap; no host recursion | 3–5 days | Low, once built |
| C. Grow the stack on demand (`stacker`-style) | Grow the stack when it runs low | Small natively | No help on WASM |

**Recommendation: A, with B as the fallback** if S1.6c's measurement shows WASM can't reach depth 2,000 in a 64 MB stack. scadqr is the deepest corpus file; the measurement records its peak.

**The rest of the evaluator:**
- **Limits:**
  - steps, call depth, list and string length, the estimated memory, `include` depth and triangles;
  - each a `LimitKind` in a typed error, as Rhai bounds operations, call levels and sizes;
  - on WASM a panic aborts and can't be caught, so the limits fire first (rule 13).
- **Cancellation:** `CancelFlag` (in `sampo3d-geometry` after P0.4) is polled every 4,096 steps, and inside one boolean through `CancelToken::from_flag` (P0.3).
- **Wall time** is the host's: the Swift side cancels after 20 s (AD-6, decided).
- **Errors:**
  - **The error type:** `ScadError { kind, diagnostics }`, where `kind` is `Syntax`, `Evaluation`, `Geometry` or `Limit(LimitKind)`.
  - **Each diagnostic** has a stable code, a severity, its file and span, a lowercase message, and a trace of the calls that led there.
  - **The types** are `thiserror`, `Send + Sync + 'static` (C-GOOD-ERR).
  - **Warnings** use our own words and are compared with the oracle's by kind and count (decided).
- **Containment** (decided):
  - **`Strict`** stops at the first error, as OpenSCAD does. Conformance runs and exports use it.
  - **`PerStatement`** keeps building the other top-level statements and marks the result partial. The editor's preview uses it.
  - That the oracle stops at an error is fixture 14; a probe confirms it for a geometry error.
- **Integer safety:** every count, index or size taken from a number goes through one checked conversion helper, where NaN, a negative or a huge value gives a warning or a limit error. Counts multiply with `checked_mul`, since release builds don't check overflow (Cargo's profiles).

### 5.5 The CSG tree, hashing and the cache (AD-4)
- **The tree:**
  - the spike's `Node`, with named types throughout: `Point2`, `Point3`, `Size2`, `Size3`, `Affine3` (3×4, rows), and `Affine2` if `Shape::transform` needs it;
  - `Color { rgba, children }`;
  - `Modifier { Highlight | Background, children }`;
  - `!` and `*` resolved by the evaluator (fixture 40b).
- **The types:**
  - they live in `sampo3d-geometry` (`types.rs`), and `sampo3d-csg` re-exports them;
  - they're newtypes over arrays (C-NEWTYPE), with `From<[f64; 3]>`, `Debug`, `Clone`, `Copy` and `PartialEq` (C-DEBUG, C-COMMON-TRAITS);
  - glam isn't at any boundary.
- **Hashing:**
  - a canonical encoding of each node's kind and parameters, with −0 as 0 and every NaN as one NaN, plus its children's keys;
  - one fixed algorithm (FNV-1a over 64 bits), never a per-process hasher;
  - a cache hit compares full keys.
- **The cache:**
  - an LRU of built solids and shapes, bounded by triangles (256 MB on a phone), owned by the engine;
  - `Send + Sync` (C-SEND-SYNC); whether manifold-rust's types are `Send` is checked first in S1.8.
- **Parts:**
  - top-level objects stay separate until export;
  - colors travel through booleans by original ID;
  - in preview mode, `#` and `%` subtrees become marked parts.

### 5.6 Portable math (AD-5, S0)
- **One module, `sampo3d_csg::math`:** the SCAD crates' only caller of `libm`, checked by Review and a CI grep. The workspace-wide ban list stops std math everywhere.
- **It copies S0's model:**
  - `fmod` reduction;
  - folds to ±45° for `sin` and `cos`, and to ±90° for `tan`;
  - one multiplication by the constant π/180;
  - the exact table at multiples of 30° and 45°;
  - the signs-of-zero table;
  - the inverse functions' snapped results, at exactly the cases the probe shows, with 180/π;
  - `log(x)` as `ln(x) / ln(10)`.
- **The spike's general 1e-12 snap goes:** no logged source supports it.
- **NaN from 1e20 up** follows the probe; S1.2 adds a probe for the threshold between 1e16 and 1e20.
- **SCAD's `min()` and `max()`** return their first argument on ±0 (S0's `powers` probe), tested in S1.7.
- **The rerun build** for §4's math-library rule is a `--cfg scad_platform_math` build that swaps `libm` for std. It's a cfg, not a feature, so it can't leak into a shipped build (rule 16). Only the conformance job builds it.

### 5.7 Comments, the formatter and the Customizer
- **Options:** a full lossless syntax tree in the rowan style, or **a trivia table beside the tree** (recommended).
  - The lexer keeps every comment and run of whitespace as a token with its span, in a side list.
  - A test proves that the tokens plus the trivia rebuild the source byte for byte.
- **Why the table:**
  - the Customizer (S2) reads comments by their position relative to top-level assignments;
  - the formatter (S2) interleaves comments by span;
  - neither needs a second tree.
- **If wrong:** rowan can come later behind the same `Parse`.
- **In S1:** the table and its round-trip test only.

### 5.8 The file resolver
- **The trait:** `FileResolver::read(&self, path: &SourcePath) -> Result<Arc<str>, ResolveError>`, injected into the `SourceSet`.
- **Its implementations:**
  - in-memory, for tests and WASM;
  - the file system, for the CLI and the corpus;
  - a sandboxed one, the app's, at S3.
- **AD-6's path rules** live in `SourceSet`, so every resolver gets them.

### 5.9 Text
- **What S1 builds:**
  - Liberation Sans, regular and bold, in `third_party/fonts`, OFL-1.1 (decision 7 as amended; listed in `rust/NOTICE.md`);
  - a size mode fitted to fixture 24;
  - curves flattened by fragment count, through `sampo3d-text`.
- **Later:** Serif and Mono at S4, when a file needs them.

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
  - `Engine::render(&SourceSet, &Resolved, &Values, &Run, &Context) -> Result<Rendered, ScadError>`.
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
- **The CLI** (`sampo3d-scad-oracle`): `scad-run <file>`, and `scad-conformance`.

## 7. Work breakdown
Each piece is one engineer and one PR into `main`, cut from `main` after #41 merges (see "Where it lands"). Pieces stay under about 600 changed lines and split before review if they grow. "Lane" marks what can run at once (two sessions build at a time). Every acceptance list includes §4's gates and checklist.

### W0: Step 0 (§3)
P0.0 first. Then P0.1 and P0.2 together (docs, then config and conversions). Then P0.3 and P0.4, which share `sampo3d-geometry` and so run one after the other.

### W1: foundations
| # | Piece | Files | Acceptance | Lane, after |
|---|---|---|---|---|
| S1.1 | **Syntax crate:**<br>- port the spike's lexer and parser under the new names;<br>- spans on arguments and list elements; `SourceId`; trivia; syntax-error codes;<br>- precedence: unary minus binds looser than `^` (`-2 ^ 2` is −4);<br>- the `scad_parse` fuzz target, seeded from `spec/scad` | `rust/crates/sampo3d-scad-syntax/**`, `rust/fuzz/fuzz_targets/scad_parse.rs`, `rust/fuzz/Cargo.toml` | The spike's parser tests pass; trivia round-trip on every fixture and corpus file; 10 minutes of fuzzing with no crash; builds alone on WASM | A, after W0 |
| S1.2 | **Named types and portable math:**<br>- `types.rs` in geometry;<br>- the `sampo3d-csg` skeleton with `math`;<br>- a probe for the NaN threshold | `sampo3d-geometry/src/{types,lib}.rs`; `rust/crates/sampo3d-csg/{Cargo.toml,src/lib.rs,src/math.rs}`; `spec/scad/probe/trig-huge.scad` | Unit tests reproduce `probe/trig`, `inverse-trig` and `powers` bit for bit, except the listed known differences (`exp(1)`, `pow(10, 23)`) | B, after W0 |
| S1.3 | **The conformance runner and CLI, harness first:**<br>- reads `spec/scad/expectations/**`;<br>- compares `ECHO` exactly, warnings by kind and count, and measures against §4;<br>- writes the results and the generated support matrix;<br>- adds `spec/scad/compat.toml` and `spec/scad/known-differences.toml`;<br>- puts the pass counts in the job summary | `rust/crates/sampo3d-scad-oracle/src/bin/*`, `spec/scad/compat.toml`, `spec/scad/known-differences.toml` | It runs against a stub engine, with everything failing, listed. It fails on:<br>- a regressed `verified` entry;<br>- a stale known difference;<br>- a ported area that drops below the spike's floor | B, after S1.1 |
| S1.4 | **Sources and resolver,** after its design sketch:<br>- `FileResolver`, `SourceSet`;<br>- interning, scopes and slots;<br>- capture and unresolved marks;<br>- `SymbolIndex` | `sampo3d-scad-syntax/src/{source,resolve,symbols}.rs` | Fixtures 03, 12 and 13 resolve as the oracle runs them; `..` can't leave a root; an `include` cycle and depth 65 are diagnostics; symbol-index tests | A, after S1.1 |
| S1.5 | **Values and frames,** after its design sketch:<br>- `Value`, `Closure`;<br>- the frame arena;<br>- dynamic `$` lookup;<br>- size accounting | `rust/crates/sampo3d-scad/src/{value,env}.rs`, `Cargo.toml` | Unit tests; a closure-returning file rendered 1,000 times in one engine keeps memory flat | A, after S1.4 |
| S1.6a | **Expressions:**<br>- operators, with `^`'s precedence;<br>- comparisons;<br>- ranges (S0's rules);<br>- comprehensions;<br>- `let`, `echo` and `assert` as expressions;<br>- tail calls;<br>- the `echo` number format | `sampo3d-scad/src/eval/expr.rs`, `src/print.rs` | Fixtures 01, 06, 07, 08, 15; probes `echo-format`, `ranges`, `ranges-degenerate` | A, after S1.5 |
| S1.6b | **Statements:**<br>- hoisting, scopes, modules;<br>- `children()` and `$children`;<br>- `for` and `intersection_for`, `if`;<br>- `include` and `use`;<br>- `!` and `*` | `sampo3d-scad/src/eval/stmt.rs` | Fixtures 02–05 and 09–14 | A, after S1.6a |
| S1.6c | **Limits, cancellation, errors,** after its design sketch:<br>- `Limits`, `LimitKind`, `Run`;<br>- the cancel poll;<br>- `ScadError`, traces, the containment modes;<br>- the native engine thread and the stack measurement | `sampo3d-scad/src/{limits,diag,engine}.rs` | Each limit hit by a test file; a cancel within 50 ms; scadqr's peak depth recorded; the stack test at the cap natively and on WASI | A, after S1.6b |
| S1.7 | **Built-in functions:**<br>- math through `sampo3d_csg::math`;<br>- `len`, `concat`, `lookup`, `search`;<br>- `str`, `chr`, `ord`;<br>- type tests, `version`;<br>- `min()` and `max()` on ±0;<br>- `rands` (MT19937 and `generate_canonical`, from their published descriptions) | `sampo3d-scad/src/builtins/functions/*.rs` | Fixtures 16–20; probes `powers` (with ±0 in `min` and `max`) and `rands`. Seeds 1.5 and over 2^32 stay known differences until probed | B, after S1.6a |

### W2: the tree and geometry
| # | Piece | Files | Acceptance | Lane, after |
|---|---|---|---|---|
| S1.8 | **Tree and builder:**<br>- `Node` with named types, color and modifier nodes;<br>- canonical hashing;<br>- the LRU cache;<br>- `Parts` with colors;<br>- cancellation | `sampo3d-csg/src/{node,hash,cache,build}.rs` | Hash tests (−0 and 0 one key, NaNs one key, stable across runs and platforms); cache hits on a second build; a cancel stops the build | B, after S1.2 |
| S1.9 | **Geometry additions, part 1:**<br>- `transform` with `Affine3`, and `Shape::transform`;<br>- `resize`;<br>- `offset_with`;<br>- `revolve_from`;<br>- `hull_points` | `sampo3d-geometry/src/{solid,shape}.rs`, `tests/ops.rs` | Unit tests for each; fixtures 23, 30 and 33–36 through S1.11 | B, after S1.8 and P0.4 |
| S1.10 | **Geometry additions, part 2:**<br>- `sphere_rings`;<br>- `from_polyhedron` (`f64`, with repairs);<br>- `minkowski_all` (convex fast path, the general sum, cancellation);<br>- export and measure by vertex index | `sampo3d-geometry/src/{solid,shape}.rs`, `tests/degenerate.rs`, `sampo3d-mesh`'s measure | Fixtures 26, 28, 32; threads-scad's bolt; the edge-touching Gridfinity bin is one piece; the degenerate corpus grows | B, after S1.9 |
| S1.11 | **Built-in modules:**<br>- primitives, transforms, booleans;<br>- `hull`, `minkowski`;<br>- both extrusions (twist and the slice count);<br>- `offset`, `resize`, `color`, the modifiers, `render`;<br>- the fragment rules, `$t`, `$preview`;<br>- mixing 2D and 3D | `sampo3d-scad/src/builtins/modules/*.rs` | Fixtures 21–23 and 25–44 within tolerance; twisted `linear_extrude` within 0.1%; every node kind with `$fn = 7` gives the expected vertex counts, so the SCAD path never falls back to `DEFAULT_SEGMENTS` | A, after S1.6c, S1.8, S1.10 |
| S1.12 | **Text:**<br>- Liberation Sans;<br>- the size mode;<br>- flattening by fragments | `third_party/fonts/`, `rust/NOTICE.md`, `sampo3d-text`, `sampo3d-scad/src/builtins/modules/text.rs` | Fixture 24 within tolerance; YAPP's box | B, after S1.11's module table |

### W3: CI, fuzzing, exit
| # | Piece | Files | Acceptance | Lane, after |
|---|---|---|---|---|
| S1.13 | **CI:**<br>- the conformance jobs (§8);<br>- the new crates in `WASM_CRATES`;<br>- `cargo hack check --each-feature`;<br>- the corpus fetch, cached | `.github/workflows/ci.yml`, and `apple.yml` for macOS | Green on its PR; the cross-platform transcript diff runs | A, after S1.11 |
| S1.14 | **Fuzzing the evaluator:**<br>- `scad_eval` under small limits (10^6 steps, depth 200, lists of 10^5);<br>- committed reproducers in `rust/fuzz/regressions/scad_*/`, replayed as tests;<br>- the parser for two minutes on every PR, and each target for ten weekly | `rust/fuzz/**`, the fuzz jobs in `ci.yml` (every PR) and `weekly.yml` | 10 minutes with no crash or hang; every crash found becomes a reproducer plus a fix | B, after S1.6c |
| S1.15 | **Exit and docs pass:**<br>- §8's exit checks;<br>- a timing table against the oracle;<br>- the generated support matrix;<br>- `docs/scad/*` updated;<br>- a draft VK decision for the SCAD crates | `docs/scad/*`, `docs/decisions.md`, `docs/README.md` | §8's exit list, checked by the verifier on `main` | after everything |
| S1.16 | **Optional: the fork as a black-box second oracle,** for triage only | `.github/workflows/ci.yml` (beside the `scad-oracle` job) | Outputs as an artifact; nobody reads its code; not on the exit path | spare slot; else S2 |

**Waves and order:**
- **W0:** about three days.
- **W1:** lane A runs S1.1, S1.4, S1.5, S1.6a, S1.6b and S1.6c; lane B runs S1.2, S1.3 and S1.7.
- **W2:** lane B runs S1.8, S1.9, S1.10 and S1.12; lane A runs S1.11 once S1.10 lands.
- **W3:** S1.13 and S1.14 together, then S1.15.
- **Retros** after W0 to W3 (§4).
- **Refresh points:** each piece ends committed, pushed and reviewed, and the manager checks the runner's pass counts. The counts only rise, and once an area is ported, its count never drops below the spike's floor: 43/46 fixtures, 340/371 probe lines, 6/6 corpus files.
- **Backlog, after S1:** random programs from a grammar, checked against the oracle weekly (suggestions §2.2).

## 8. Conformance, CI and S1's exit
- **The runner** (S1.3) is the progress bar:
  - it reads the oracle's expectations one file at a time and renders them with our engine in `Strict` mode;
  - it compares `ECHO` lines exactly and warnings by kind and count;
  - it measures against §4, with watertightness reported apart (S0's edge-touching finding);
  - it writes `results.json` and the pass counts in the job summary;
  - the support matrix is generated from `compat.toml` plus the results (AD-10), marked as generated.
- **The floor:** a ported area that falls below the spike's count fails the run.
- **Known differences** live in one reviewed file (§4 of the umbrella plan, as amended). The runner fails on an unlisted difference, and on a listed one that now passes. The first entries:
  - `version()`: 2021.01 by AD-5, where the oracle prints `[2026, 11]`;
  - `exp(1)` and `pow(10, 23)` under the rerun rule;
  - `rands` seeds 1.5 and over 2^32;
  - files S1 hasn't reached yet, by phase.
- **The rerun rule:** a differing `ECHO` line is rerun with the `scad_platform_math` build on Linux (glibc). A match there is tallied, not failed.
- **Jobs:**
  - **Linux:** fixtures, probes and the corpus (fetched by `scripts/scad-oracle-fetch.py`, cached by SHA-256), twice, with the transcripts kept.
  - **macOS:** one step in the `apple` job, the marble-run look-alike and the five models, twice.
  - **WASM:** a `wasm32-wasip1` test under Wasmtime with `--dir` for `spec/scad` and the corpus, twice.
  - **A final job** compares the transcripts and piece counts across all six runs.
- **S1 is done when:**
  1. the marble-run look-alike (fixture 45) and the five models are within §4's tolerances on macOS and Linux;
  2. every corpus file gives identical `ECHO` lines and piece counts on macOS, Linux and WASM over two runs, with known differences only as listed;
  3. `scad_parse` has run at least an hour in total with no crash, and runs on every PR (two minutes) and weekly (ten minutes); `scad_eval` the same, under small limits;
  4. every S1 crate builds alone, natively and for WASM, and the dependency check and greps pass;
  5. no S1 crate carries an `#![expect]`, and Step 0's gates pass;
  6. the clean-room log holds an attestation and source rows for every author of S1 code.

  The real `marble-run.scad` is checked locally only (decision 12).

## 9. The clean room in practice
- **Every brief carries this rule, word for word:** "Never read OpenSCAD's source code or tests, code quoted from them, or OpenRSCAD's code. Don't use your memory of them. When unsure how OpenSCAD behaves, add a probe or fixture under `spec/scad/` and let the oracle answer. Log every source you use in `docs/scad/clean-room-log.md`, and attest there before your first change."
- **What engineers may read:**
  - the OpenSCAD manual and cheat sheet, for behavior, restated in our own words;
  - the oracle's outputs;
  - S0's docs, and this plan;
  - the spike's code, once its author's rows are logged (P0.0);
  - manifold-rust, our crates, and Appendix A's references;
  - the published MT19937 paper and the C++ standard's description of `generate_canonical`.
- **What they may not read:**
  - OpenSCAD's repository, apart from the CC0 `examples/` the corpus names;
  - OpenRSCAD's code;
  - openscad-rs;
  - GPL, AGPL and NonCommercial engines;
  - the design review's working notes. Its ideas reach engineers only as restated in §2.
- **No docs lookups for OpenSCAD:** no `docs-lookup` and no Context7, since they can return quoted source. Manual pages are fetched by their own URLs.
- **The log:** each engineer attests before their first change and adds source rows as they go. The PR body links them.
- **Review:**
  - the checklist's third item (§4);
  - the manager's provenance skim;
  - the slip procedure in `docs/scad/clean-room.md`: stop, revert, rewrite by another author, and tell Alex the same day.

## 10. What could go wrong, and how we'd find out early
| Risk | Early signal | Fallback |
|---|---|---|
| Deep recursion overflows WASM's or iOS's stack before the depth limit | S1.6c's stack measurement; scadqr's peak depth | A lower measured cap on WASM, reported as a limit; option B of §5.4 (3–5 days) if under 2,000 |
| The arena's memory grows on long loops | S1.5's leak test; a 10^6-iteration loop under the memory estimate | Frames that capture nothing are reused (the design); `LimitKind::Memory` |
| Last-bit math differences change control flow, not just digits | Transcripts differing in length | The rerun rule tallies them; a probe and a fix in `math` if a model breaks |
| The general Minkowski sum is too slow | S1.10's timing against the oracle | The convex fast path first; §4's speed budgets are S2's |
| Text sizing can't be fitted to fixture 24 | S1.12's first fit | Up to two days over, then Alex decides about S2 (decided) |
| A twisted extrusion's slice rule stays unclear | Fixture 29's vertex counts | A probe sweeping `twist` and `slices` |
| manifold-rust's types aren't `Send` | S1.8's first test | A cache per thread behind a lock |
| P0.2's conversions move snapshots or vectors | P0.2's first test run | Each move reviewed and committed with its reason; tolerances never loosened |
| Oracle round trips slow pieces down | Pieces waiting on the oracle | Each wave's first piece adds the probes its wave needs |
| A clean-room slip | An untraceable constant or name in review | §9's procedure |

## 11. Estimate
- **Engineer-days:**
  - **Step 0:** 2.5–3.5. P0.2 grew by about a day for the conversions and cargo-deny, and P0.4 adds 0.5–1.
  - **W1:** 8–10.
  - **W2:** 4.5–7.
  - **W3:** 1.5–2.5.
  - **The review and fix loop:** 10–15% more.
- **In total, 16–23 engineer-days, most likely about 18:** two days above the 14–21 Alex accepted, all in Step 0.
- **Calendar:** two lanes, about 10–13 working days, plus oracle round trips and macOS CI waits.
- **What moves it:**
  - the stack measurement (option B adds 3–5 days);
  - text fitting;
  - Minkowski's speed;
  - the oracle round trips;
  - how many last-bit moves P0.2's conversions cause.
- **A re-estimate after W1** (decided).

## 12. Decisions
1. Decided (Alex, 2026-12-19): the resolver, include graph and symbol index live in `sampo3d-scad-syntax`, so the web editor never carries the evaluator.
2. Decided (Alex, 2026-12-19): conformance runs and exports stop at the first error, as OpenSCAD does; the editor preview keeps building the other top-level statements and marks the result partial.
3. Decided (Alex, 2026-12-19): warnings use our own words, and are compared with OpenSCAD's by kind and count.
4. Decided (Alex, 2026-12-19): Step 0's rule changes are decided now (the suggestions file's §1). Retro edits after each wave are approved by the director or the effort's parent, and summarized to Alex in the wave's report.
5. Decided (Alex, 2026-12-19): text may run up to two days over before Alex is asked about moving it to S2.
6. Decided (Alex, 2026-12-19): the estimate is accepted as a range, re-estimated after W1. This revision's Step 0 adds about two days (§11).
7. Decided (Alex, 2026-12-19): the std-math and `HashMap` bans hold in every crate, with no exceptions; existing uses are converted in P0.2. `f64::min` and `f64::max` aren't banned: that was Manager · Generators' ruling (2026-12-19), not Alex's.

## 13. Gaps
- **The spike's attestation:** closed. Its author's attestation, source rows and contact note were copied into the clean-room log from `spike/scad-own` (`2764b72`) on 2026-12-21, in #41 (P0.0), so its code may be reused.
- **Forge docs not read directly:** forge's plan, support matrix, dimforge research and D-69 were read through a web summary, since the architect's guard refused `git show` in forge. Check the numbers against forge before briefs go out.
- **Clippy 1.100:** each lint and `clippy.toml` key in §3, `allow-panic-in-tests` especially, is unverified against Clippy 1.100, the toolchain since #50. P0.2 checks them.
- **`missing_panics_doc`:** if it fires on an invariant `expect`, the function gets a `# Panics` section saying why it can't happen.
- **Stack use:** the bytes per evaluation level and WASM's link-time stack are unmeasured (S1.6c).
- **`Send` in the kernel:** whether manifold-rust's `Manifold` is `Send` is unchecked (S1.8).
- **What would change the picks:**
  - a WASM stack measurement under depth 2,000 (§5.4 goes to option B);
  - a formatter that needs comments attached to nodes (§5.7 goes to a lossless tree).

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
> - `cargo deny check licenses bans`;
> - your crate alone: `cargo build -p <crate> --locked`, natively and with `--target wasm32-unknown-unknown`.
>
> The workspace denies:
> - `missing_docs`, `unsafe_code` and `unreachable_pub`;
> - `clippy::unwrap_used`, `panic`, `todo`, `unimplemented` and `dbg_macro` outside tests;
> - `undocumented_unsafe_blocks`;
> - `allow_attributes` and `allow_attributes_without_reason`;
> - `missing_errors_doc` and `missing_panics_doc`;
> - what `rust/clippy.toml` bans.
>
> Never weaken a gate. To silence a lint on one item, use `#[expect(lint, reason = "…")]`, never `#[allow]`, and say why in the PR.
>
> **Errors and panics:**
> - library errors are a `thiserror` enum that implements `std::error::Error` and is `Send + Sync + 'static`, never `anyhow` (binaries and tests may use it);
> - messages are lowercase with no trailing period;
> - fallible public functions document `# Errors`, and anything that can panic documents `# Panics`;
> - bad input never panics: it's an error, a finding or a diagnostic;
> - `expect` only for an invariant the code guarantees, with the invariant as its message;
> - on WASM a panic aborts and can't be caught, so the evaluator stops through its limits (depth, steps, list and string size, memory, triangles) first;
> - a C or UniFFI boundary (S2) runs every call inside `catch_unwind`, and release keeps `panic = "unwind"`.
>
> **Numbers and order** (rule 14, in every crate):
> - std transcendental math (`sin` … `to_degrees`, on `f64` and `f32`) is banned everywhere: SCAD code calls `sampo3d_csg::math`, other code calls `libm`;
> - `sampo3d_csg::math` copies OpenSCAD's degree handling as S0's probe found it: the exact table, the folds, the π/180 constant, snapped inverses, and the signs of zero;
> - `HashMap` and `HashSet` are banned: use `IndexMap`/`IndexSet` or `BTreeMap`/`BTreeSet`;
> - keys canonicalize −0 to 0 and every NaN to one NaN;
> - counts and indexes made from numbers go through the checked conversion helper and `checked_*`;
> - no `Instant` or `SystemTime` in a library's `src/`: the host owns wall time.
>
> **Types and crates:**
> - boundaries take the named types `Point2`, `Point3`, `Size2`, `Size3` and `Affine3` (3×4, rows);
> - glam only inside a crate, with its `libm` feature on;
> - manifold-rust's types stay inside `sampo3d-geometry`;
> - `pub(crate)` by default, with nothing public just for a test;
> - `sampo3d-scad-syntax` depends on no geometry;
> - features only add things: test switches are `--cfg` flags;
> - new dependencies are checked against forge D-23 (`cargo deny` checks them too) and listed in `rust/NOTICE.md`;
> - every source file starts with its SPDX line.
>
> **Tests:**
> - test first where a fixture or probe pins the behavior;
> - expected values come from the oracle or from first principles, never from memory;
> - test names a non-Rust reader understands ("`sin(90)` is exactly 1");
> - rustdoc examples run as tests;
> - a fuzz crash becomes a committed reproducer plus a fix;
> - American English in names, comments and docs.
>
> **The clean room:**
> - never read OpenSCAD's source or tests, code quoted from them, or OpenRSCAD's code, and don't recall them;
> - no `docs-lookup` or Context7 for OpenSCAD;
> - log your sources and your attestation in `docs/scad/clean-room-log.md`;
> - every constant or special case cites a probe, fixture or manual page.
>
> **Your PR:**
> - under about 600 changed lines;
> - signed off (DCO), no Claude attribution, a release note, `Refs h3ckman/sampo-3d#44`;
> - says how it was checked, its sources, and what's not done;
> - an independent reviewer checks it at its SHA, and each must-fix names its source.
