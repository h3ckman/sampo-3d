# The SCAD clean-room log ([h3ckman/ViewportKit#38](https://github.com/h3ckman/ViewportKit/issues/38))

**Status:** Current · **Updated:** 2026-12-19

The dated record the [clean-room protocol](clean-room.md) asks for: every source each author used for SCAD work, every accidental contact with a forbidden source, and each author's attestation. Append-only: a correction is a new row that says what it corrects.

## Sources
**Columns:** the date; the author; the source, with its commit or release where it has one; what it was used for.

| Date | Author | Source | Used for |
|---|---|---|---|
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | forge `origin/main`: `docs/plans/scad-engine.md`, `docs/plans/scad-engine-support.md`, `docs/research/scad-engine.md`, `docs/research/dimforge.md`, `docs/decisions/D-69-our-own-scad-engine.md`, `D-23-license-boundaries.md` | The plan, the support matrix, the corpus rules and the clean-room law; the marble-run look-alike was written from the research's §2 description only |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [Using OpenSCAD in a command line environment](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Using_OpenSCAD_in_a_command_line_environment) | The oracle's command line: `--backend`, `--export-format binstl`, `-D`, `--summary`, `.echo` export, `$preview` on the command line |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [Other Language Features](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Other_Language_Features) | Fragments (`$fa`, `$fs`, `$fn`), `$t`, `$preview`, how `echo` rounds and prints numbers |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [Mathematical Functions](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Mathematical_Functions) | `rands` and its seed; the math built-ins for the probe |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [General](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/General) | Value types; ranges, their inexact steps and reversed ends |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [Transformations](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Transformations) | `resize` and `auto`, `multmatrix` rows, `offset` modes, `minkowski`, `hull`, `color` forms |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [2D to 3D Extrusion](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/2D_to_3D_Extrusion) | `linear_extrude` parameters, `rotate_extrude`'s angle and start, profiles crossing the axis |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [Primitive Solids](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Primitive_Solids) | `sphere`, `cylinder` forms, `polyhedron` face order and repair cases |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [Text](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Text) | How `size` relates to a capital's height; alignment; fonts |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Manual, [Customizer](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Customizer), [Mathematical Operators](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Mathematical_Operators), [List Comprehensions](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/List_Comprehensions), [Type Test Functions](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Type_Test_Functions), [User-Defined Functions and Modules](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/User-Defined_Functions_and_Modules), [Include Statement](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Include_Statement), [CSG Modelling](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/CSG_Modelling), [Using the 2D Subsystem](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Using_the_2D_Subsystem), [2D Primitives](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/2D_Primitives), [Conditional and Iterator Functions](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/Conditional_and_Iterator_Functions), [String Functions](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/String_Functions) | Fetched and searched for the behaviours the fixtures cover; not read in full |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | [OpenSCAD cheat sheet](https://openscad.org/cheatsheet/) (v2021.01) | The list of built-ins and their parameter names, to give each a fixture |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | [openscad.org/downloads.html](https://openscad.org/downloads.html); the GitHub releases list of `openscad/openscad` (API); [`OpenSCAD-2026.11-RC1-x86_64.AppImage.sha256`](https://github.com/openscad/openscad/releases/download/openscad-2026.11-RC1/OpenSCAD-2026.11-RC1-x86_64.AppImage.sha256) | Finding and pinning the oracle's build: 2026.11's final release isn't out, RC1 (2026-12-15) is the newest. The AppImage itself wasn't downloaded or run here |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | `openscad/openscad` at `2127234` (tag `openscad-2026.11-RC1`): the folder listing of `examples/` (API) and 14 files from it, plus `examples/COPYING-CC0.txt` | Each file's licence notice (a CC0 dedication at its end) and its opening comment, to choose corpus files. No other folder of that repository was listed or opened |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | `kennetek/gridfinity-rebuilt-openscad` `910e22d`, `mrWheel/YAPP_Box` `aaf0dc7`, `rcolyer/threads-scad` `7ff8eb1`, `xypwn/scadqr` `a27e1fe`, `Irev-Dev/Round-Anything` `061fef7`, `BelfrySCAD/BOSL2` `e3d3317` | Licence files read in full; headers searched for other licences; entry files' Customizer variables and includes read to choose each render's settings |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | `h3ckman/manifold-rust` at `8eb0202` (Apache-2.0), ViewportKit `feat/generators` at `aa71c3a` | The kernel's and `viewportkit-geometry`'s public APIs, for [`geometry-additions.md`](geometry-additions.md) |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | The oracle's first run, GitHub run 50536720618 (OpenSCAD 2026.11-RC1, Linux): its `expectations.json` | Black-box observation: committed as `spec/scad/expectations/`; the numbers probe's findings in [`oracle.md`](oracle.md) |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | Published algorithms tested as hypotheses against `rands`' outputs: MT19937 (Matsumoto and Nishimura, 1998) and the C++ standard's `generate_canonical`; reference values from Python's `decimal`, macOS's C library and Rust's `libm` 0.2.16 (MIT) | Identifying the generator and comparing the probe's numbers; no OpenSCAD code involved |
| 2026-12-19 | Engineer · SCAD S0 (Claude, AI) | The oracle's second run, GitHub run 50538270283 (OpenSCAD 2026.11-RC1, Linux): its `expectations.json`, including `runner_math` (glibc 2.43's own results, through Python's `math`), and the Gridfinity bin's STL | Black-box observation: the 2D and echo-only corpus results; which math library OpenSCAD's numbers match; the edges where the bin touches itself |

## Contacts with forbidden sources
None.

## Attestations
**Engineer · SCAD S0** (Claude, an AI agent, model claude-opus-5-5; briefed by Manager · Generators for S0 of forge `docs/plans/scad-engine.md`), 2026-12-19, for the clean-room protocol and this log, the corpus manifest and its scripts, the fixtures and the numbers probe, the measuring tool, the oracle job and the geometry additions spec:

> I have not read OpenSCAD's source code or its tests, or code quoted from them, and I didn't use my memory of them for this work. What I know of OpenSCAD's behaviour comes from its user manual, its cheat sheet and its observed outputs, as logged here. I didn't copy the manual's wording.
>
> My general knowledge of the OpenSCAD language comes from training. For this work I checked behaviour against the sources logged here, and I didn't knowingly recall OpenSCAD's source or tests. Where I wasn't sure how OpenSCAD behaves, I wrote a probe or a fixture instead of relying on memory.

When this was first written, no OpenSCAD outputs had been observed yet; the first run's outputs (run 50536720618) were read on the same day, as logged above. Opened from OpenSCAD's repository: only the `examples/` files above and the release metadata. `marble-run.scad` was never opened.
