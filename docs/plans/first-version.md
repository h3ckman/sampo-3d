# Plan: Sampo3D's first version ([h3ckman/sampo-3d#1](https://github.com/h3ckman/sampo-3d/issues/1))

**Status:** in progress (started 2026-12-11) · **Updated:** 2026-12-17 (0.1.0 and 0.2.0 released)

**Goal:** a standalone, open 3D viewport that anyone can drop into an iPhone, iPad or Mac app to open a common 3D file and navigate it well, and that Forge's every 3D view is built on (forge D-52): the Workspace plate, SlicerKit's G-code preview, Quick Look previews, the AR view, later risk heatmaps and print simulation.

## Stands alone
- **One line to a working viewer:** `ModelViewer(url:)` opens a file and gives the full navigation, home view, standard views and accessibility, with no app code.
- **Common formats, read in:** STL (ASCII and binary), OBJ (with MTL colours), 3MF (core, units, build items, components, the Production extension), PLY, USD/USDZ, and glTF/GLB. Apple's Model I/O and RealityKit read OBJ, PLY, STL and USD; Sampo3D adds 3MF and glTF/GLB and hardens STL (forge-ios's `MeshImport` moves here). Units are explicit (millimetres by default for printing formats); axes convert to Z-up. STEP is out (it needs a CAD kernel).
- **Out:** snapshots and thumbnails as images (for Quick Look, file lists, sharing); a USDZ for AR Quick Look.
- No Forge or SlicerKit types anywhere in the API.

## Products
| Product | What | Depends on |
|---|---|---|
| `Sampo3D` | `ViewportCamera` (Z-up orbit camera, fitted home view, standard views, saved state), `ViewportInput` (the gesture rules below), hit-testing and `ViewportRenderer` protocols, SwiftUI overlays (labels, scale bar, axis gizmo, view cube), accessibility | SwiftUI, UIKit/AppKit; camera maths and gesture decisions build and test on Linux |
| `Sampo3DFormats` | Readers for the formats above into a plain mesh type (positions, normals, indices, colours, parts, units) | Foundation, Model I/O where available |
| `Sampo3DRealityKit` | RealityKit renderer for meshes: lighting, selection highlight, handles (move, rotate, scale), snapping; `ModelViewer` | Sampo3D, Sampo3DFormats, RealityKit |

## Interaction rules (the spec)
- **One finger:** orbit around the point under the finger (fall back to the view centre on empty space), or drag whatever it started on (a handle or a selected object).
- **Two fingers:** screen-space pan (the point under the fingers stays under them), pinch zooms toward the fingers, twist rolls only when turned on.
- **Taps:** double-tap fits or goes home; a tap selects; two- and three-finger taps undo and redo (apps opt in).
- **Feel:** inertia with damping on orbit and pan; snapping to front, top, side and iso through a view cube; Reduce Motion turns inertia and animated transitions off.
- **Apple Pencil:** grabs objects and handles while fingers navigate; hover shows what would be grabbed (iPad Pro); squeeze or double-tap cycles tools.
- **iPad and Mac pointer, trackpad, keyboard:** scroll pans, pinch zooms, right or middle drag pans, ⌥-drag orbits, arrow keys orbit and nudge, menu commands for views; full keyboard access.
- **Later:** visionOS (look and pinch with the same camera).

## Apple first
Evaluate before writing our own: RealityKit's `realityViewCameraControls`, entity-targeted SwiftUI gestures, Model I/O readers, Quick Look and AR Quick Look. Use each where it keeps the rules above; record what doesn't fit, and why, in `docs/decisions.md`.

## Android, later
Not shared code by default, a shared spec: `docs/spec.md` holds the interaction rules and camera numbers, plus JSON test vectors (gesture sequences and the camera states they must produce) that both the Swift and a Kotlin implementation run, like SlicerKit's conformance kit. A Kotlin Sampo3D would use Jetpack Compose for input and overlays and Filament (Apache-2.0) or SceneView for drawing. Options kept open, decided when the Android app starts (forge D-29): share the camera maths and format readers as a Rust core (our engine's language) through UniFFI, or Kotlin Multiplatform for the logic. The test vectors make any of them safe.

## Steps, in order
| # | Step | Issue | State |
|---|---|---|---|
| 1 | Repo setup: licence, README, agent files, docs layout, CI (docs check, Swift build and tests on macOS and Linux) | sampo-3d#1 | done (2026-12-11) |
| 2 | Evaluate Apple's pieces; write `docs/spec.md` (rules, numbers, test vectors) | sampo-3d#1 | done (2026-12-11): VK-4, [`spec.md`](../spec.md), 28 vectors |
| 3 | `Sampo3D` core: camera, input, protocols, overlays, test vectors passing | sampo-3d#1 | done (2026-12-11) |
| 4 | `Sampo3DFormats`: STL, OBJ, 3MF, PLY, USD/USDZ, glTF/GLB with fixtures | sampo-3d#1 | done (2026-12-11, VK-7) |
| 5 | `Sampo3DRealityKit` and `ModelViewer`; sample app; DocC | sampo-3d#1 | done (2026-12-11, VK-8); the sample app, snapshots and USDZ export are 5b–5d |
| 5a | Rust readers (VK-9, forge D-53): the crate, UniFFI bindings, the XCFramework build, the shared conformance suite, fuzzing | sampo-3d#1 | done (2026-12-11) |
| 5b | Sample app (*Viewing 3D models on iPhone and iPad*, `Examples/ViewingModels`): open a file, navigate, select, arrange, share | sampo-3d#1, #7 | done (2026-12-11); runs on the iPhone and iPad simulators, and CI runs its UI tests on both; not yet tried on a device |
| 5c | Snapshots and thumbnails as images (Quick Look, file lists, sharing) | sampo-3d#1 | done (2026-12-11, VK-10) |
| 5d | USDZ export for AR Quick Look | sampo-3d#1 | done (2026-12-11, VK-10; passes `usdchecker --arkit`) |
| 5e | First binary release of the readers (Alex approves); then the Swift readers are removed | sampo-3d#1 | in progress: the binaries shipped in 0.1.0 (2026-12-11); the Swift readers are still in `Sampo3DFormats` |
| 6 | First release 0.1.0 (Alex approves) | sampo-3d#1 | done (2026-12-11; 0.2.0 on 2026-12-12) |
| 7 | SlicerKit's G-code preview and forge-ios's canvas, Quick Look and AR adopt it (forge `docs/plans/shared-viewport.md`) | SlicerKit#36 | not started |

## Before a release
- CI is green, including *Sample on iPhone* and *Sample on iPad*: the sample opens every bundled model, in time, on both simulators.
- Someone has run the sample by hand on a simulator (or a device) and opened a file from Files, a bundled model, and shared one.
- Nothing whose cost grows with the model runs on the main actor (reading, snapshots, exports).

## How we'll know it's done
- A new SwiftUI app shows a 3MF, STL or USDZ file with full navigation in a few lines, using only Sampo3D.
- The test vectors pass; the same gestures do the same thing in every Forge 3D view.
- Benchmarks: smooth orbit with a million-triangle mesh on a recent iPhone; G-code preview numbers unchanged.
