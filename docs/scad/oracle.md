# The SCAD oracle, corpus and numbers probe ([h3ckman/sampo-3d#44](https://github.com/h3ckman/sampo-3d/issues/44))

**Status:** Current; findings from runs 1 and 2 (GitHub runs 50536720618 and 50538270283, OpenSCAD 2026.11-RC1) · **Updated:** 2026-12-21

How we learn what OpenSCAD does without reading its code ([clean room](clean-room.md)): OpenSCAD renders our files and others' in CI, and its answers become the numbers our engine must match, within forge `docs/plans/scad-engine.md` §4's tolerances. This is S0 of that plan.

## The pieces
| Piece | Where | What it does |
|---|---|---|
| Corpus manifest | [`spec/scad/corpus.toml`](../../spec/scad/corpus.toml) | Third-party files: source, pinned commit, path, SHA-256, licence, phase, what each exercises |
| Fetch | [`scripts/scad-oracle-fetch.py`](../../scripts/scad-oracle-fetch.py) | Fetches each source at its commit into a cache and checks every SHA-256, the licence files' too |
| Fixtures | [`spec/scad/fixtures/`](../../spec/scad/fixtures) | Our own small files (MPL-2.0), one per feature the first slice needs, and a marble-run look-alike |
| Numbers probe | [`spec/scad/probe/`](../../spec/scad/probe) | Our own files that `echo` OpenSCAD's numbers bit by bit |
| Drivers | [`spec/scad/drivers/`](../../spec/scad/drivers) | Our own top-level files for libraries that draw nothing alone (threads-scad) |
| Measuring tool | `scad-measure`, in [`rust/crates/sampo3d-scad-oracle`](../../rust/crates/sampo3d-scad-oracle) | Reads an STL or 3MF, welds it, prints volume, surface, bounds and pieces as JSON |
| Runner | [`scripts/scad-oracle-run.py`](../../scripts/scad-oracle-run.py) | Renders every file, keeps its console lines in order, measures, times, writes `expectations.json` |
| The job | `scad-oracle` in [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) | The only place OpenSCAD runs |

## The corpus
- **Third-party files are never committed.** The manifest pins each source by commit; a `git` source is fetched whole at that commit, since models include their own libraries; a `raw` source (OpenSCAD's `examples/`) one file at a time. Every listed file and every licence file is checked by SHA-256, so a changed file fails the fetch.
- **Licences:** permissive only, from forge research §5's list, each read in the source's own licence file at its commit on 2026-12-19:

  | Source | Licence | Commit |
  |---|---|---|
  | Gridfinity Rebuilt | MIT (two notices in one file, hence GitHub's NOASSERTION) | `910e22d` |
  | YAPP_Box | MIT | `aaf0dc7` |
  | threads-scad | CC0-1.0 | `7ff8eb1` |
  | scadqr | MIT | `a27e1fe` |
  | Round-Anything | MIT | `061fef7` |
  | BOSL2 | BSD-2-Clause | `e3d3317` |
  | OpenSCAD's `examples/` | CC0-1.0, in each file | `2127234` (the 2026.11-RC1 tag) |
- **The first slice** (plan §4): a 2×2 Gridfinity bin, YAPP's default box, an M8 bolt from threads-scad (through our driver), a 25-module QR code from scadqr's demo, and Round-Anything's demo. The marble run is our look-alike, fixture 45.
- **Later phases:** BOSL2's test files and std.scad (S4) are pinned but not rendered: S4's runner splits their `[[test]]` blocks. OpenSCAD's CC0 examples (S4) are rendered now, since they're cheap.
- **Our own files** aren't in the manifest. Each says what it exercises and its phase in its header.
- **How each file is rendered:** to binary STL by default; to `.echo` for a file that draws nothing (`// Oracle: echo` in our header, `output = "echo"` in the manifest); to SVG for a 2D top level (`// Oracle: 2d`, `output = "2d"`), measured by OpenSCAD's own `--summary` only. Our 2D fixtures go through a 1 mm `linear_extrude` instead, so a volume is an area.

## The measuring tool
`scad-measure <file>` reads any format `sampo3d-formats` reads (STL and 3MF from OpenSCAD), in millimetres with Z up, appends every part, welds exactly equal positions, and prints one line of JSON:

```json
{"format":"stl","parts":1,"triangles":12,"vertices":8,"volume":1000.0,"surface":600.0,
 "bounds":{"min":[0.0,0.0,0.0],"max":[10.0,10.0,10.0]},"pieces":1,"watertight":true}
```

- **Volume** is signed, positive when wound outward, in mm³; **surface** in mm²; **bounds** in mm, each the shortest decimal that reads back as the file's `f32` position (101.6, not 101.59999847).
- **Pieces** are connected surfaces after welding; two solids touching at one vertex count as one.
- **Exit status:** 1 with the reason on standard error when a file can't be measured, and 2 on a usage error.
- **Why a binary of its own:** it's glue between two crates (`sampo3d-formats` reads, `sampo3d-mesh` measures), it must never ship in the XCFramework, and S1's conformance runner can reuse it. It has no library API to keep stable.
- **Tests:** `cargo test -p sampo3d-scad-oracle`, on meshes of known volume: the format fixtures, and solids from the geometry core written as binary STL. They run with the workspace in `ci.yml`'s `rust` job.

## The job
- **Where:** the `scad-oracle` job in `ci.yml`, beside the repo's other Linux checks (forge D-70 keeps one Linux workflow).
- **Triggers:** CI's `changes` job runs it when `spec/scad/**`, `docs/scad/**`, the oracle crate or `scripts/scad-oracle-*.py` change, and on every `workflow_dispatch` of CI.
- **OpenSCAD:** the official Linux AppImage, pinned by name and SHA-256 in the job's `env`, checked with `sha256sum`, extracted (no FUSE) and run headless. 2026.11's final release isn't out yet (checked 2026-12-21): the pin is RC1 (2026-12-15), and moving to the final release changes three lines.
- **Fonts:** `fonts-liberation`, so `text()` uses Liberation Sans as the plan requires.
- **Each render:** `--backend Manifold`, binary STL (or `.echo` or SVG, as above), `--summary all`, any `-D` overrides from the manifest, and `OPENSCADPATH` set to the source's checkout for drivers. Ten minutes per file at most; a timeout is recorded, not fatal.
- **Artifacts:** `scad-oracle-expectations` (90 days) and `scad-oracle-meshes`, the STLs and SVGs (14 days). The run's summary page has a table of every file and the differences from the committed expectations.
- **Last step:** the expectations check (below), so a run whose files have no current expectations shows red until they're committed.

**`expectations.json`** holds:
- `openscad`: the version line, the release file and its SHA-256, the back end;
- `generated`, the runner's platform and C library, and the manifest's SHA-256;
- `files`, one per render, in order: `id` (`probe/…`, `fixture/…`, `corpus/…`), `path`, `kind`, `phase`, `defines`, `exit_code`, `timed_out`, `render_seconds`, then `echo`, `warnings`, `errors` and `trace` (console lines in OpenSCAD's order), `measure` (`scad-measure`'s JSON, or `null` with `measure_error`), `openscad_summary` (its own `--summary` JSON) and `log_tail`.
- `runner_math`: the runner's own C library (glibc, through Python's `math`) on the probe's inputs, as bits, so OpenSCAD's numbers can be checked against the platform's.

**Locally:** run the fetch (`./scripts/scad-oracle-fetch.py`, into `$TMPDIR/scad-corpus`) and `scad-measure`. Never OpenSCAD: the runner takes any `--openscad` binary only so CI can pass the AppImage.

## The committed expectations
[`spec/scad/expectations/`](../../spec/scad/expectations) holds what OpenSCAD said, without what changes from run to run (timings, logs, the runner's paths):
- **`oracle.json`:** the OpenSCAD release (version, file, SHA-256), the back end, and the runner's C library;
- **one file per rendered file,** named by its id (`probe/trig.json`, `fixture/25-cube.json`, `corpus/gridfinity-bin-2x2.json`):
  - the rendered file's SHA-256, how it was rendered, its `-D` overrides and exit code;
  - its `echo`, `warnings` and `errors` lines in order;
  - `measure` (`scad-measure`'s volume, surface, bounds, pieces, watertightness, triangles and vertices);
  - `openscad_geometry` (OpenSCAD's own bounding box, facets and vertices).
- **Why one file per rendered file:** a change to one fixture or one OpenSCAD release shows as a diff in that file alone, and S1's conformance runner reads one expectation at a time. Keys are sorted, so a rerun with the same OpenSCAD changes nothing.
- **Updating them:** download a run's `scad-oracle-expectations` artifact and run `./scripts/scad-oracle-expectations.py <expectations.json>`. Every run also shows its differences from the committed files on its summary page.
- **The check:** `cargo test -p sampo3d-scad-oracle --test expectations` fails when a probe, fixture or rendered corpus file has no expectations, has them for another version of the file (by SHA-256), or has a malformed one, and when expectations remain for a file the oracle no longer renders. It runs with the workspace's tests and at the end of every oracle run.

## The numbers probe
The plan's AD-5 makes our numbers portable (`libm`, degree trig exact at multiples of 90°), and its `ECHO` rule counts last-bit differences from OpenSCAD's own math library rather than failing them. The probe shows what OpenSCAD's numbers are, bit by bit:
- **[`_exact.scad`](../../spec/scad/probe/_exact.scad):** spells a number's sign, exponent and 53-bit significand as small integers, which `echo` prints exactly, using only halving, doubling, `floor` and subtraction, which are exact whatever the math library;
- **[`trig.scad`](../../spec/scad/probe/trig.scad):** `sin`, `cos`, `tan` at 0, 30, 45, 60, 90, 180, 270 and 360°, negatives, `-0`, and huge angles up to 1e300, with the signs of zeros (`1 / x` gives `inf` or `-inf`);
- **[`inverse-trig.scad`](../../spec/scad/probe/inverse-trig.scad):** `asin`, `acos`, `atan`, `atan2` at special values, `PI`, and whether radians come back as exact degrees (`acos(-1) == 180`);
- **[`echo-format.scad`](../../spec/scad/probe/echo-format.scad):** how `echo` and `str` print integers, tiny and huge numbers, `-0`, many digits, rounding boundaries, `nan` and `inf`, lists, ranges and functions;
- **[`ranges.scad`](../../spec/scad/probe/ranges.scad):** inexact steps (`[0:0.1:1]` and others): how many elements, and the last one's bits. [`ranges-degenerate.scad`](../../spec/scad/probe/ranges-degenerate.scad) holds zero, NaN and reversed steps alone, so a hang costs nothing else;
- **[`rands.scad`](../../spec/scad/probe/rands.scad):** seeded values and their bits, counts, and whether a seed carries over to the next call;
- **[`powers.scad`](../../spec/scad/probe/powers.scad):** `pow` and `^`, `exp`, `ln`, `log`, `sqrt` at edge values, and the signs of `min`, `max`, `abs`, `round`, `floor` and `ceil` around zero.

## The runs
**Run 1,** GitHub run 50536720618, 2026-12-19: OpenSCAD 2026.11-RC1 on `ubuntu-latest` (glibc 2.43), 74 files, none slower than 0.25 s.
- **69 rendered cleanly.** No timeouts, and every geometry file has at least one piece.
- **Five corpus files failed to export**, our manifest's mistake rather than OpenSCAD's: their top level is 2D (`round-anything-examples`, `example-recursion`, `example-list-comprehensions`, `example-module-recursion`) or draws nothing (`example-echo`). From the next run they render as `2d` and `echo`, and their expectations change then.
- **Warnings in twelve of our files are the behaviour under test,** among them:
  - assignment overwritten (fixture 02);
  - unknown variables after a scope (03);
  - a default that can't see an earlier parameter (04);
  - reversed ranges and `len` of a range (08);
  - `use` hiding the library's variables (12);
  - vector length mismatch (15);
  - `rotate_extrude`'s deprecated start at 180° (30);
  - mixing 2D and 3D (41);
  - `$fa` clamped to 0.01 (42).
- **One finding for S1:** `gridfinity-bin-2x2` is one piece, but OpenSCAD's own STL isn't watertight after welding. 8 of its 20,494 edges are shared by four triangles: parts of the bin touch along an edge. It's an S1 item in [`geometry-additions.md`](geometry-additions.md#solids-that-touch-along-an-edge).

**Run 2,** GitHub run 50538270283, 2026-12-19, the same OpenSCAD:
- **Five corpus files changed, as expected:**
  - the four 2D files now render as SVG, with OpenSCAD's bounding box and contour count; its `--summary` gives no area for 2D;
  - `example-echo` renders as `.echo`.
- **The other 69 expectation files came out byte for byte the same,** so the committed form doesn't churn between runs.
- **`runner_math`, glibc's own bits on 142 of the probe's inputs, settled the open questions below.**

## What the probe found
The evidence is in `spec/scad/expectations/probe/`. Each claim below was checked bit by bit, by recomputing every value with Python's `decimal` (correctly rounded), macOS's C library, and Rust's `libm` 0.2.16, the library the plan's AD-5 names.

### Trigonometry in degrees
- **Exact at every multiple of 30° and 45°:**
  - `sin(30) = 0.5`, `cos(60) = 0.5` and `tan(45) = 1`.
  - `sin(45)` and `cos(45)` have the same bits, and `sin(30)`, `sin(150)` and `−sin(210)` are all exactly 0.5.
  - A C library's `sin` of the radian angle is 1 to 9 ulps off at those angles, so OpenSCAD has its own table there.
- **Everywhere else, `sin` and `cos` follow this model in every probed case, bit for bit with Rust's `libm` in step 4:**
  1. reduce the angle with `fmod(a, 360)`, which is exact;
  2. fold it to [−45°, 45°] around the nearest multiple of 90°;
  3. convert by multiplying by the constant π/180, one rounding: `d · (π/180)`;
  4. take `sin` or `cos`, with the quadrant's swap and sign.
- **`tan`:**
  - exact at multiples of 30° and 45°;
  - `+inf` at 90° and 450° (also −270°), `−inf` at 270° and −90°;
  - elsewhere `tan` of `fmod(a, 180)` folded into [−90°, 90°], times the constant π/180. With `libm` this reproduces all 15 probed angles off the table bit for bit, including the three that were 1 ulp off in run 1 (1000030°, 1e16° and 1/3°): those came from computing π/180 in two steps.
- **Signs of zero:**

  | Function | Gives +0 | Gives −0 |
  |---|---|---|
  | `sin` | 360°, −360°, 720° | −0, 180°, −180°, 540° |
  | `cos` | 90°, 450°, −270° | 270°, −90° |
  | `tan` | −0, 360°, −360° | 180°, −180°, 540° |

- **Huge angles:**
  - reduced exactly up to at least 2^53: `sin(1e15 + 90) = sin(10°)`;
  - `nan` from 1e20 up, for all three functions;
  - where between 1e16 and 1e20 it starts isn't pinned yet.
- **Which library:** glibc and Rust's `libm` give the same bits for `sin`, `cos` and `tan` on every probed argument. macOS's library differs in `tan` in 7 of `runner_math`'s cases. What our engine must copy is the degree reduction, the constant π/180, the exact table and the signs of zero.

### Inverse trigonometry, returning degrees
- **Exact whole degrees where a C library is off:**
  - `asin(1) = 90`, `acos(−1) = 180`, `atan(1) = 45`;
  - also `asin(±0.5) = ±30`, and `asin` of the doubles nearest √2/2 and √3/2 gives exactly 45 and 60.

  The true values for those double arguments are 1 to 2 ulps away, and so are glibc's own results converted to degrees in any order. So OpenSCAD snaps them. The other 25 of 31 results are the correctly rounded degree value, signs of zero included (`asin(−0) = −0`). Where they differ by order, they match glibc's radians times the constant 180/π.
- **`atan2`:**
  - `atan2(±0, +0) = ±0`;
  - `atan2(±0, −0)` and `atan2(±0, −1)` give ±180;
  - `atan2(±inf, ±inf)` gives exactly 45 and −135.
- **Out of range:** `asin(1.5)` and `acos(1.5)` are `nan`; `atan(inf) = 90`.

### Powers, logarithms, roots
- **`exp`, `ln` and `sqrt` are correctly rounded in every probed case.**
  - **The one direct difference from `libm` found:** `libm`'s `exp(1)` is 2.7182818284590455, one ulp above OpenSCAD's correctly rounded 2.718281828459045. The plan's rule (rerun on the runner's own library, count rather than fail) covers it.
  - `exp(709.8)` is `inf` and `exp(−745)` is 5e-324.
  - `sqrt(−0)` is −0.
- **`pow(10, 23)` is 1.0000000000000001e+23,** one ulp above the correctly rounded 1e+23, at an exact tie. glibc's own `pow` gives exactly OpenSCAD's bits, so OpenSCAD calls the platform's `pow`; `libm` and macOS give 1e+23.
- **Other cases match the correctly rounded value:** `pow(2, 0.5)`, `pow(10, −1)`, `pow(10, 22)`, `pow(1.0000001, 1e7)`.
- **`log(x)` is `ln(x) / ln(10)`, not `log10`:**
  - `log(1000) = 2.9999999999999996`, as does `log(10, 1000)`;
  - `log(b, x)` is `ln(x) / ln(b)`.
- **Special cases:**
  - `pow(0, −1) = +inf`, `pow(−0, −1) = −inf`;
  - `pow(nan, 0) = 1`, `pow(1, nan) = 1`, `pow(−1, inf) = 1`;
  - a negative base with a fractional exponent gives `nan`.
- **Precedence:** unary minus binds looser than `^`, so `-2 ^ 2` is −4.
- **Zeros:**
  - `min` and `max` of 0 and −0 return their first argument;
  - `abs(−0)` and `sign(−0)` are +0;
  - `round(−0.4)`, `ceil(−0.5)` and `−0 * 1` are −0;
  - `−0 + 0` is +0.

### How `echo` prints numbers
`str` prints numbers the same way.
- **Six significant digits, trailing zeros dropped:** `0.333333`, `9.0072e+15`, `1.79769e+308`.
- **Whole numbers up to 999999 print whole.** From 1e6 on they print in exponent form without zero padding: `1e+6`, `1.23457e+8`. The manual's `1e+06` is an older format.
- **Small numbers stay in fixed notation down to at least 1e-5:** `0.00001`, `0.000012345`. By 1e-300 they're in exponent form; the boundary isn't pinned yet.
- **A tie at the sixth digit rounds up:** 1234565 prints as `1.23457e+6` and 123456.5 as `123457`. Otherwise the binary value decides: 12345.65 is stored just below the tie and prints as `12345.6`.
- **Special values:**
  - −0 prints `0`;
  - `nan` and `−nan` both print `nan`;
  - infinities print `inf` and `-inf`.
- **Other values:**
  - ranges print as `[0 : 1 : 10]`, `[0:3]` as `[0 : 1 : 3]`;
  - a function prints as its source, `function(x) (x * 2)`;
  - strings print between quotes with nothing escaped.
- **`version()` is `[2026, 11]`,** so `version_num()` prints `2.02611e+7`.

### Ranges
- **Element i is `start + i × step`,** one multiplication rather than repeated additions: `[10:-0.3:0]` ends at 0.09999999999999964, the multiplied value.
- **The end is included with a tolerance:** `[0:0.1:0.3]` has 4 elements, although (0.3 − 0) / 0.1 is 2.9999999999999996. Its last element is 3 × 0.1 = 0.30000000000000004, past the end.
- **Other inexact steps:**
  - `[0:0.1:1]` and `[0:0.7:7]` have 11 elements;
  - `[0:0.01:1]` has 101, `[0:0.001:1]` 1001;
  - `[10:-0.3:0]` has 34.
- **A step the wrong way gives `[]`** with a warning ("begin is greater than the end, but step is positive"). So does `[3:1]`: 2026.11 doesn't swap the ends as the manual says 2021.01 did.
- **Degenerate steps:** a zero step gives `[]` with a "too many elements (4294967295)" warning; a NaN step gives `[]`.

### `rands`
- **The generator:** MT19937, 32-bit, seeded by its reference initialisation. Each value is made from two 32-bit outputs, (a + b·2^32) / 2^64, as the C++ standard's `generate_canonical` does in GCC's library, then scaled to `min + (max − min) · u`.
- **Bit-for-bit matches:**
  - all 5 values for seed 42;
  - all 4 for seeds 0 and 1;
  - seed 7 on [10, 20).

  Both algorithms are public: MT19937's paper and the C++ standard. They were tested as hypotheses against the outputs.
- **Seeds:**
  - a seeded call repeats exactly;
  - seed −7 acts as 2^32 − 7;
  - seeds 1.5 and 4294967297 don't map to any candidate tried yet.
- **Counts:** 0 → 0 values, 2.7 → 2, −1 → 1.
- **Bounds:** reversed bounds (5, 1) give values between them, as `5 + (1 − 5) · u`; equal bounds give the bound.

### So, which math library
- **glibc, on the Linux oracle.** Every probed result off OpenSCAD's own degree table matches glibc's bits, from `runner_math`. That includes the two places where glibc isn't correctly rounded or differs from other libraries: `pow(10, 23)`, and `asin`, `acos` and `atan` at 0.5, where macOS differs.
- **Rust's `libm` 0.2.16 matches glibc in 140 of the 142 `runner_math` cases.** The two differences are both 1 ulp:
  - `exp(1)`: glibc is correctly rounded, `libm` one ulp high;
  - `pow(10, 23)`: `libm` is correctly rounded, glibc one ulp high.

  The plan's rule (rerun on the runner's library, count rather than fail) covers both. macOS's library differs from glibc in 14 cases.
- **For S1:**
  - copy OpenSCAD's degree rules exactly: the exact table at multiples of 30° and 45°; folding to ±45° for `sin` and `cos`, and to ±90° for `tan`; the constants π/180 and 180/π; snapped inverse results; signs of zero;
  - copy the `echo` format exactly;
  - use `libm` for the rest;
  - count `exp` and `pow` last-bit differences under the rerun rule.

### Next probes
- the angle where trig turns to `nan`, between 1e16 and 1e20;
- how fractional, negative and over-2^32 seeds map, with whether a seed carries over to an unseeded call, alone in a file (this run's file had other seeded calls in between);
- the boundary between fixed and exponent form for small numbers;
- an `ln`, `exp` and `pow` sweep over the corpus's own arguments, to count how often `libm` and glibc differ there.
