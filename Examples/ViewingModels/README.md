# Viewing 3D models on iPhone and iPad

Open a 3D model, navigate it the way every Sampo3D view does, arrange its parts on a plate,
and share it as a USDZ for AR Quick Look or as a picture.

## Overview

The sample lists two bundled models (a 3MF with components and a color, and a glTF binary) and
any file you open from the Files app: STL, OBJ, PLY, 3MF, glTF or GLB, and USD or USDZ. Choosing
one reads it off the main thread with `ViewportMesh(contentsOf:)` and places it on a 235 mm
plate in a `ModelSceneView`.

It's a universal app built on a `NavigationSplitView`: on iPad the models sit in a sidebar next
to the plate; on iPhone the split view collapses into a stack.

## Configure the sample code project

Open `ViewingModels.xcodeproj` in Xcode 27 or later. The project depends on Sampo3D through
the repository's root package (`../..`), so it builds the code in your checkout, and uses four
products: Sampo3D (camera and gestures), Sampo3DFormats (the readers),
Sampo3DRealityKit (the scene and its view), and Sampo3DWGPU (the wgpu renderer,
forge D-56). It needs iOS 18 for `RealityView`.

The Rust library (the readers, the renderer and the generators, one XCFramework, VK-14) comes
from the release that `rust/ffi.lock.json` names, once one exists. A local build replaces it:
`scripts/build-ffi.sh` writes `rust/build/`, which `Package.swift` prefers.

To run on a device, create `Configuration/Team.local.xcconfig` (Git ignores it) with your team,
for example `DEVELOPMENT_TEAM = ABCDE12345`. The simulator needs nothing.

## Navigate

`ModelSceneView` puts Sampo3D's gesture layer over a `RealityView`. Drag to orbit around the
point under your finger, pinch and drag with two fingers to zoom and pan, double-tap a part to
fit it or empty space to go home; with a pointer, drag with the right button to pan and scroll
to zoom toward the pointer. `ViewportCommands` adds a View menu with zoom, reset, and the
standard views.

## Arrange

Tap a part to select it, then drag it across the plate, or use the handles of the tool chosen in
the toolbar: arrows to move along X or Y, a ring to turn, a knob to scale. Drags snap to 1 mm,
15°, and 5 % steps (finer with Apple Pencil; hold ⇧ to turn snapping off), and Undo and Redo in
the toolbar step through them.

## Share

The Share button shares `scene.export(named:)`, a `ModelExport`: a copy of the objects as placed
that becomes a USDZ in meters with Y up, which AR Quick Look shows at its real size, or a
1024-pixel PNG drawn on the CPU. Both are made off the main actor, only when someone shares:
their cost grows with the model, and on the main actor they would freeze the screen.

## Draw with wgpu or RealityKit

The plate draws with Sampo3D's wgpu renderer when it's linked, and with RealityKit otherwise.
The Renderer menu (the cube in the toolbar) switches between the two on the same scene, so the
same model, camera, selection and handles can be compared. Both draw at up to 120 frames a
second on ProMotion screens: the app sets `CADisableMinimumFrameDurationOnPhone`.

## Test the viewport on your iPhone

1. **Sign and install.**
   - Create `Configuration/Team.local.xcconfig` with your team, for example `DEVELOPMENT_TEAM = ABCDE12345`. A free personal team works; its builds run for 7 days, then need installing again.
   - Choose your iPhone as the run destination and Run (⌘R).
   - The first time, turn on Developer Mode on the iPhone (Settings › Privacy & Security), and trust the developer under Settings › General › VPN & Device Management.
2. **Try the plate.** Open Pair or Cube, or a big STL or 3MF from Files (the folder button).
   - Orbit with one finger, pan with two, pinch to zoom. Double-tap empty space to go home, or a part to fit it.
   - Tap to select. Drag the selected part, or its arrows, to move it.
   - Switch the tool (Move, Rotate, Scale) in the toolbar, and undo with two fingers.
   - Drag a part past the plate's edge: what lies outside the build volume turns red with stripes.
   - Compare with the Renderer menu: wgpu, then RealityKit.
3. **Run the renderer benchmark.** Open the stopwatch in the toolbar (Renderer Benchmark).
   - For each renderer (wgpu, RealityKit) and size (20 k, 1 M, 5 M triangles), tap Run and keep the phone still until a result line appears.
   - Each line gives:
     - the first frame;
     - orbit frames per second on the screen's refresh rate, with median and 95th-percentile frame times and slow frames (over one and a half refresh intervals);
     - picking time;
     - memory added.
   - Send the lines (a screenshot is fine). They're forge D-56's device gate: wgpu replaces the RealityKit plate when it's no worse on these, with orbit and scrub at 120 Hz.

## Measure

The stopwatch in the toolbar opens a benchmark. It times every bundled model, and any file in
the app's Documents/Benchmark folder (copy big ones there with Files or Finder), from the start
of reading to the first frame: reading (off the main actor), `await scene.add` (its points
moved off the main actor), building RealityKit's meshes, and the first frame, plus the longest
the main actor was busy. RealityKit's first scene in the app is timed on its own row; it costs
about a second whatever is shown. Results are kept in Documents as JSON.

## Measure this device's memory limit

In Debug builds, `MemoryProbe.swift` measures how much memory iOS gives the app
(h3ckman/sampo-3d#81). Launched with `-MemoryProbe run`, it logs the device, its memory and its
GPU, then allocates 64 MiB at a time, writing to every page, and records the footprint before
each step until iOS ends the app. The next launch turns that log into a device profile
(`spec/memory/device-profile.schema.json`) and a PerfKit run file, in the app's
`Documents/MemoryProbe/<date>-<model>/`. A simulator isn't killed for memory, so there the probe
stops itself at 4 GiB; only a device gives a real limit.

The probe reads wgpu's limits through `RenderContext.gpuFacts()`, which no release carries
yet, so it builds against the local XCFramework (with a release's library, its profile says
wgpu's facts weren't measured, and why).

**Before you start:** `Configuration/Team.local.xcconfig` with your team, as above; Xcode signed
in to that team (Settings › Accounts); the device paired with this Mac, unlocked, with
Developer Mode on (Settings › Privacy & Security). The first build may ask for your login
keychain's password, to sign.

With the device's name in place of `<device>` and your team in place of `<TEAM>`, from the
repository's root:

1. `scripts/build-ffi.sh --slice ios --slice ios-simulator --slice macos`
2. `xcodebuild build -project Examples/ViewingModels/ViewingModels.xcodeproj -scheme ViewingModels -configuration Debug -destination "platform=iOS,name=<device>" -derivedDataPath .build/memory-probe -allowProvisioningUpdates`
3. `xcrun devicectl device install app --device "<device>" .build/memory-probe/Build/Products/Debug-iphoneos/ViewingModels.app`
4. `xcrun devicectl device process launch --console --device "<device>" org.sampo3d.samples.ViewingModels<TEAM> -- -MemoryProbe run` returns when iOS ends the app, after about a minute. The `--` passes `-MemoryProbe run` to the app rather than to devicectl.
5. `xcrun devicectl device process launch --console --device "<device>" org.sampo3d.samples.ViewingModels<TEAM>` writes the profile; press Control-C once the app's window shows.
6. `xcrun devicectl device copy from --device "<device>" --domain-type appDataContainer --domain-identifier org.sampo3d.samples.ViewingModels<TEAM> --source Documents/MemoryProbe --destination ~/Desktop/memory-probe`

Each run's folder holds `probe.log`,
`<date>-<model>-<os><version>-entitlement-<on|off>.device-profile.json` and the matching
`.run.json`. If step 6 copies only part of the folder (devicectl's help speaks of copying a
file, and this wasn't tried on a device), list the files with `xcrun devicectl device info files --device "<device>" --domain-type appDataContainer --domain-identifier org.sampo3d.samples.ViewingModels<TEAM> --subdirectory Documents/MemoryProbe`
and copy each with step 6, its `--source` set to the file's path.

To measure with the increased-memory-limit entitlement on, add
`CODE_SIGN_ENTITLEMENTS=Configuration/MemoryProbe.entitlements` to step 2 and repeat steps 2 to 6;
the profile's `increasedMemoryLimit` and its file name say which way it was signed.

**Where profiles go:** each device run's folder (`<time>-<model>`, as the app wrote it) goes,
whole, into `spec/memory/devices/`: its profile, its run file, and `probe.log`, which also
records the memory available at every step. There they're test fixtures for budgets:
`rust/crates/sampo3d-field/tests/spec_memory.rs` checks each against the schema and checks
that its files agree. Commit device runs only; a simulator's numbers are the Mac's. Apple's
documentation doesn't say whether a free personal team may use the Increased Memory Limit
capability; if step 2 then fails to sign, the team can't, and that run needs a paid team.

## Test

`ViewingModelsUITests` opens every bundled model and checks that its 3D view appears, and the app
answers, within a few seconds, and runs the benchmark to check that each bundled model is on
screen within a second. CI runs them on an iPhone and an iPad simulator. There the limits are 45
seconds to open a model and 20 seconds to be on screen, a guard against hangs on CI's slower
virtual GPU (Alex, 2026-12-20, [#48](https://github.com/h3ckman/sampo-3d/issues/48)); the
benchmark tracks speed. `SAMPO_UI_MODEL_OPEN_LIMIT_SECONDS` and `SAMPO_UI_ON_SCREEN_LIMIT_SECONDS`
set them, through xcodebuild's `TEST_RUNNER_` prefix; with neither set, the tests use 4 s and 1 s.
