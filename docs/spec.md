# Sampo3D interaction spec

**Status:** current for 0.1 (2026-12-11) · **Updated:** 2026-12-23 (photo to 3D: the host's own memory, read in place)

What every Sampo3D implementation does with a camera and with input, stated so another implementation (Kotlin on Android, later) can match it exactly. The Swift reference is `ViewportCamera` and `ViewportInput`; the test vectors in [`spec/vectors`](../spec/vectors) are the contract. Decisions behind it: [`decisions.md`](decisions.md) VK-4 and VK-5.

## World and screen
- **World:** millimetres, right-handed, **Z up**. For a printer, the origin is the bed's front-left corner, +X right, +Y toward the back. Formats in other units or axes are converted on import (`Sampo3DFormats`).
- **Screen:** points, origin at the view's top-left, y down (SwiftUI and UIKit; AppKit views are flipped to match).

## Camera
A turntable camera: `target` (mm), `yaw`, `pitch`, `distance` (mm), `verticalFieldOfView`, `roll` (radians).
- `backward = (cos pitch · sin yaw, −cos pitch · cos yaw, sin pitch)`; `position = target + backward · distance`; `forward = −backward`.
- `right = level · cos roll + (level × forward) · sin roll`, with `level = (cos yaw, sin yaw, 0)`; `up = right × forward`. Yaw 0 looks from the front (camera on −Y); yaw π/2 from the right. A positive roll turns the picture clockwise.
- Projection: perspective with the vertical field of view; a point's depth is its distance along `forward`. `project` and `ray(through:)` are exact inverses.

## Numbers
| Quantity | Value |
|---|---|
| Vertical field of view | 40° |
| Home view angle | yaw 0, pitch 30° |
| Pitch range | −85° to +89° |
| Distance range | min(20 mm, ¼ home) to 4 × home |
| Orbit | 0.4° per point of drag; 15° per arrow key |
| Pan keys | 5 % of the distance per ⇧ arrow |
| Zoom | distance ÷ pinch scale; 1.15× per wheel notch or ⌘+/⌘− |
| Home margin | 10 % (distance = radius ÷ sin(narrowest half-angle) × 1.1, radius = half the box diagonal, at least 1 mm) |
| Transitions | 0.3 s, smoothstep; none with Reduce Motion |
| Coasting | starts at ≥ 100 pt/s, velocity × 0.998 per ms, stops below 20 pt/s; none with Reduce Motion |
| Long press | 0.35 s |

## Home view and fitting
- **Home** frames the renderer's bounds (or a given focus point, which a printer's plate view sets to the bed's centre a quarter of the way up) from the home angle, fitted to the part of the view not covered by other interface (edge insets) and centred in it: fit the half-angles `atan(tan(fov/2) · visibleHeight / height)` and `atan(tan(fov/2) · visibleWidth / height)`, take the narrower, then pan by half the inset difference so the focus sits in the middle of the visible part.
- While the camera is at home it is *nil*: it refits whenever the view size, the insets or the bounds change, until a gesture or key moves it.
- **Fit** (a double tap on an object) keeps yaw, pitch and roll and applies the same rule to the object's bounds.
- **Standard views:** top (pitch 89°), bottom (−85°), front (yaw 0), rear (π), left (−π/2), right (π/2), the default view (yaw 0, pitch 30°); they keep the home view's target and distance and clear roll.

## Moves
- **Orbit** for a drag of (dx, dy) points: yaw −= dx · rate, pitch += dy · rate (clamped): the model follows the finger. Around a **pivot** (the surface point under where the drag started), the whole rig turns: the target's offset from the pivot rotates about the level axis by −Δpitch (the clamped change), then about +Z by Δyaw. Over empty space the pivot is the target.
- **Pan** by (dx, dy) at depth d: target += (up · dy − right · dx) · worldPerPoint(d), with `worldPerPoint(d) = 2 · d · tan(fov/2) / viewHeight`. The depth is the point under the fingers (the surface if there is one, else the target's); that point stays under the fingers.
- **Zoom toward an anchor** by factor f: clamp the new distance, take the applied factor a = distance ÷ new distance, then target = anchor + (target − anchor) ÷ a and distance ÷= a. The anchor is the surface point under the fingers or pointer, else the point under them at the target's depth; it stays where it is on screen. Keys zoom toward the target.
- **Pinch** (two fingers): from the camera when they came down, zoom toward the anchor by the total scale, roll by the total rotation if roll is on, then pan by the total translation of their centre at the anchor's new depth.

## What a drag grabs
The renderer reports the nearest handle within its touch target (whether the point is on its drawn shape, and its depth) and the nearest object under the point (its depth to the surface, and whether it's selected). Then, in order:
1. On a handle's drawn shape, in front of the object: the **handle**.
2. On the selected object (any object for the Pencil or a long press), if it's movable: the **object**. Read-only views report objects as not movable, so drags over them orbit about them.
3. Within a handle's touch target: the **handle**.
4. Otherwise the **camera** (orbit).

What the drag grabs is decided where the finger, Pencil or pointer came down, not where the drag was recognised.

## Input rules
- **One finger** or the primary button: grabs by the rule above, else orbits about the pivot. ⌥ with the primary button always orbits.
- **Long press:** grabs with "any object"; on empty space it does nothing.
- **Pencil:** grabs with "any object" and fine precision. It runs alongside one finger: the Pencil drags content while the finger orbits. Hovering reports what it would grab.
- **Only one content drag at a time:** a second source that would grab orbits instead (if no camera gesture runs) or does nothing.
- **Two fingers:** pan, pinch and (if turned on) twist together as one gesture. They end a one-finger orbit and take over; they do nothing while a finger drags content (a Pencil drag doesn't stop them).
- **Secondary or middle button:** pans at the depth of the point under it.
- **Wheel:** 1.15× per notch toward the pointer. **Trackpad scroll:** pans by the scroll delta. **Trackpad pinch:** as two fingers.
- **Taps:** a tap selects (the content decides what). A double tap fits the object under it, or goes home on empty space. Two- and three-finger taps undo and redo, only when the app turns them on.
- **Pencil double tap or squeeze:** the content's tool action.
- **Keys:** plain arrows go to the app first (to nudge a selection) and orbit 15° if it doesn't use them; ⌥ arrows always orbit; ⇧ arrows pan 5 % of the distance (up arrow moves the picture up); ⌘= or ⌘+ zooms in, ⌘− out, ⌘0 goes home. Everything else goes to the app.
- **Coasting:** releasing an orbit or a pan above 100 pt/s keeps it going with the velocity decaying as above. Any new gesture, key, or transition stops it.
- **Transitions** (home, fit, standard views) animate over 0.3 s; a camera set by the app while one runs is ignored.
- **Reduce Motion:** no coasting, no animated transitions.

## Test vectors
Each file in `spec/vectors/` is one JSON object:

```json
{
  "name": "01-orbit-empty-space",
  "rule": "One finger on empty space orbits about the view's center, 0.4° a point",
  "view": { "x": 800, "y": 600 },
  "scene": { "bounds": {...}, "boxes": [{ "id": 1, "min": [x, y, z], "max": [x, y, z] }], "selected": 1,
             "undoTaps": false, "allowsRoll": false },
  "camera": { "target": [x, y, z], "yaw": 0, "pitch": 0.5236, "distance": 700, "verticalFieldOfView": 0.6981, "roll": 0 },
  "events": [ { "type": "dragBegan", "source": "touch", "start": { "x": 40, "y": 40 }, "location": {...} }, ... ],
  "expect": { "atHome": false, "camera": {...}, "content": ["begin object 1 standard", "move", "end"] }
}
```

- **Scene:** axis-aligned boxes hit-tested by ray casting (the depth is the entry point's); the selected box has one move handle 6 mm beyond its +X face at its centre height, whose touch target is within 22 points of its projected position and whose drawn shape is within 6. `camera: null` starts at home.
- **Events:** `dragBegan` (source, start, location, modifiers), `dragChanged` (location, snapping), `dragEnded` (velocity, cancelled), `pinchBegan` (location = centre), `pinchChanged` (scale, translation, rotation; totals), `pinchEnded`, `scroll` (translation), `zoom` (steps, location), `tap`, `doubleTap`, `multiFingerTap` (touches), `key` (key, modifiers, appHandles), `coast` (step coasting at 1/120 s until it stops). Transitions are instant in vectors.
- **Content calls** are logged as `begin <handle moveX | object N> <standard | fine>`, `move` or `move unsnapped`, `end`, `cancel`, `tap`, `undo`, `redo`, `hover …`, `pencil action`.
- **Tolerances:** target 0.01 mm per 100 mm of distance, distance 0.1 %, angles 1e-4 rad.
- The expectations were produced by the Swift reference and checked against the analytic tests (`CameraTests`, `GestureTests`); regenerate with `SAMPO3D_WRITE_VECTORS=1 swift test --filter VectorTests` and review the diff.

## Formats
Every reader turns bytes into parts (positions, optional normals and colors, triangle indices, an optional part color) in **millimeters with Z up**. STL, OBJ, PLY and 3MF are millimeters and Z up unless the file says otherwise (3MF's `unit`); glTF is meters and Y up (x, y, z becomes x, −z, y). Options override the unit and up axis and set a triangle budget (20 million by default). Colors are linear RGBA (sRGB values in files are converted). Mirroring transforms flip the winding back so triangles stay counter-clockwise from outside. A 3MF's parts each carry their **build item**: its place in the build (from 0) and its transform (twelve numbers, row-major 4×3, points as row vectors, translation in millimeters). An item made of components, such as a Production extension `p:path` part, gives several parts with the same item. By default the item's transform is applied to the positions; an option leaves it out, so the parts stay in their object's coordinates (component transforms inside the item still applied) with the transform beside them. A transform that mirrors is reflected in the winding only when it's applied: left beside the parts, their triangles keep the object's winding, and a caller that applies a mirroring transform flips them itself. A build item's transform that isn't finite, in `f64` as written or in the `f32` the positions are moved in (as written, and with its translation scaled to millimeters), is malformed.

Two options lower what a read holds. **Without normals**, every part's normals are absent (renderers shade it flat), and an STL's corners that are the same point, bit for bit after conversion (−0 and 0 alike), become one vertex, in the order they first appear. **A triangle target** reduces a mesh of more triangles than the target by vertex clustering: a grid over each part's bounds with `n` cells along its longest side, `n` starting at ⌊√(target ÷ 6)⌋ (between 1 and 2000) and shrinking to ⌊n × 0.95 × √(target ÷ got)⌋ (at least one fewer, and at least 1) until at most the target remain; each corner moves to the average of the corners in its cell, triangles whose corners share a cell are dropped, and the reduced part is indexed with no normals or vertex colors. A mesh read whole shares the target between its parts by their triangles, and a part within its share stays as it is; a binary STL is reduced as it streams, so only the reduced mesh is held. A reduced mesh records the file's own triangle count. Swift's own readers (used without the Rust library) don't reduce, and a read with a target throws there. These options are tested by the crate's and the package's own tests, not the conformance suite.

The conformance suite is [`spec/formats/expected.json`](../spec/formats/expected.json) with the files in `spec/formats/fixtures`: each case names a file (or inline bytes), options, and the unit, triangle and part counts, part names, bounds, enclosed volume, normals, colors and 3MF build items a reader must produce, or the error it must give (`tooLarge`, `malformed`, `empty`). The Rust crate and the Swift package both run it.

The writers: **binary STL**, millimeters, facet normals from the winding, the caller's text as the 80-byte header (cut at a character boundary; a header starting `solid` is written after `binary `). **3MF** (core specification 1.3): one object per part, each placed by its build item's 12-number transform (row-major 4×3, points as row vectors), unit `millimeter`, the caller's metadata (3MF's own names, or `prefix:name` in a namespace the caller declares), an optional PNG thumbnail with its package relationship, entries deflated with fixed times so the same input writes the same bytes. Both read back through the readers above.

## Mesh tools
The tools that make a scan printable, ported from forge-ios MeshKit and pinned to its output: **units** (a source's meters per unit and up axis to millimeters, Z up), **repair** (weld within a tolerance, drop degenerate and repeated triangles and a third triangle on an edge, drop specks below a share of the largest piece, orient consistently, fill holes by ear clipping or a fan, orient outward), the **plane cut** (keep the normal's side, cap each closed rim flat with its holes) and its **suggested base** (the lowest flat band, else a sliver off the bottom), **decimation** (quadric edge collapses that keep a watertight mesh watertight), **scale** about the footprint's center at the base, and **centering** on the bed. They compute in `f64` and work on any triangles, manifold or not. A **`MeshRecipe`** (forge-ios `spec/mesh-recipe.schema.json`, format 1) lists the steps by `op` (`convertUnits`, `repair`, `decimate`, `planeCut`, `scale`, `centerOnBed`); the core replays them in order, in `f64` from first to last, and refuses an unknown step or a newer format.

## Photo to 3D: fields to meshes
Sampo3D's half of photo to 3D (h3ckman/sampo-3d#72): a model's **triplane** and its **decoder**, or a ready **grid**, made into a closed, printable mesh. The inputs are three versioned formats, each a JSON manifest with a safetensors sidecar beside it, whose schemas and examples are the contract with the conversion pipeline (h3ckman/forge-ios#408): [`triplane.schema.json`](../spec/formats/triplane.schema.json), [`triplane-decoder.schema.json`](../spec/formats/triplane-decoder.schema.json) and [`field-grid.schema.json`](../spec/formats/field-grid.schema.json), with an example of each in [`spec/formats/examples`](../spec/formats/examples). A reader refuses a newer version, an unknown field, a sidecar whose shape or dtype disagrees with its manifest, and a `data.file` that isn't a relative path inside the manifest's folder (no root, no `..`, no link leading out).

- **Decoding** follows TripoSR's `extract_mesh` exactly: grid point i of n is `linspace(0, 1, n)[i]` scaled to −radius..radius, then back to −1..1. Each plane is read with `grid_sample` (bilinear, `align_corners` false, zero padding) at its two axes (TripoSR: (x, y), (x, z), (y, z)). The three samples are concatenated or averaged, the layers run in order, and density = activation(output + bias). The grid is z fastest, and denser is inside. The CPU reference is the source of truth. The GPU (a wgpu compute shader, in slabs that fit the adapter's buffer limits) matches it within 1e-5 relative at 32 bits, and within 1e-3 with 16-bit storage where the adapter has `SHADER_F16` and every weight and triplane value fits 16 bits (at most 65504; otherwise automatic precision uses 32-bit and 16-bit precision is refused). A grid is 2 to 512 points a side. Against the original PyTorch TripoSR's golden outputs (13 photos, 192³ and 256³), the CPU and the 32-bit GPU agree within 1e-3 relative, with at most 8 samples changing side of the iso level, and 16-bit storage within 6e-2 with at most 256; the test (`sampo3d-field`'s `tests/golden.rs`) runs when `SAMPO3D_GOLDEN_TRIPOSR` names the data's folder, which is private and never in git. The caller may pass a memory budget in bytes: the decode's peak (the densities, plus on the GPU two slabs, the triplane and the weights) is computed first, and over the budget nothing is allocated.
- **Surface extraction:** marching cubes over the grid padded with one sample of empty space on every side, so a shape that reaches the grid's edge is capped half a cell beyond it. Each face's segments cut every inside corner off by itself, so the two cells sharing a face draw the same segments. Each cell's loops are fanned from a corner whose diagonals cross the cell, or around a new middle vertex. Crossing points are interpolated linearly, kept 0.001 of an edge from its ends, and sit halfway on a padding edge. The surface is watertight and oriented outward by construction. On the golden grids it reproduces every vertex of PyMCubes' meshes (within 0.0015 of a cell), with the volume within 5e-3 and the area within 3e-3: the two split ambiguous cells differently.
- **Printable:** scaled to the height asked for, repaired (without welding: the extraction already shares its vertices, and at 256³ and 40 mm the scan repair's 0.001 mm weld would merge crossing points it keeps apart), cut at the suggested base, scaled again so the height is exact, and centered on the bed. The report gives closed or not, the triangle count and the bounds in millimeters, Z up.
- **The host's own memory** (h3ckman/sampo-3d#94): a triplane or grid can also come from memory the host holds, borrowed for one call and read in place, 32-bit or 16-bit. A 16-bit number is widened exactly as it's read, so it decodes and meshes byte for byte as the same numbers widened first, and a triplane in a Metal buffer decodes byte for byte as the same numbers handed over. The buffer must be CPU-readable (shared storage), long enough, on the decoder's device, and bound at an offset the GPU takes (32 bytes on Metal); otherwise the call fails and says which, never copying instead.

## The G-code move buffer
What the G-code layer draws from, so any G-code reader can feed it (SlicerKit's GCodeKit produces it; Sampo3D never depends on SlicerKit). A document of *n* moves is two arrays, little-endian, uploaded once:

- **Points:** *n* + 1 positions, 12 bytes each (`x`, `y`, `z` as 32-bit floats, packed), millimetres with Z up. Move *m* runs from point *m* to point *m* + 1, so moves are continuous; a reader that meets a gap inserts a zero-width travel.
- **Segments:** *n* records of 16 bytes: `width` (mm), `height` (mm), `speed` (mm/s), each a 32-bit float, then `info`, a 32-bit unsigned integer: kind in bits 0–7, line type in 8–15 (an index into the palette's 256 line types, which the reader assigns), tool in 16–23 (from 0), fan in 24–31 (0–255).

That's 28 bytes a move. **Kinds:** 0 travel, 1 extrusion; every other value (GCodeKit writes 2 for a retraction) draws nothing.

**What's drawn**, for moves `first ..< first + count` of the document:
- An **extrusion** whose line type is visible and which is at least 0.00001 mm long is a bead: a prism along the move with a diamond cross-section `max(width, 0.05)` wide and `max(height, 0.05)` tall whose top edge is the path (the nozzle's tip sits on the bead), with pointed ends reaching half the width beyond each end. Normals point away from the axis, so it shades round.
- A **travel** is a line between its points when travel is shown.
- The **tool marker**, when shown, is a cone with its tip at a point, as tall as the frame says.

**Colours** (linear RGBA). A colouring picks one of:
- **line type:** the palette's colour for the line type;
- **tool:** the palette's tool colour `min(tool, toolCount − 1)`, with `toolCount` clamped to 1…16;
- a **numeric** value, read through a five-stop gradient: speed; fan as `fan / 255`; height; width; volumetric flow, `max(0, (width − height) · height + π/4 · height²) · speed` (mm³/s). The gradient position is `t = (value − min) / (max − min)`, or 0.5 when `max − min ≤ 0.000001`, clamped to 0…1; stops sit at 0, ¼, ½, ¾ and 1 and colours blend linearly between them.

**Limits:** a scene holds at least one move and at most 1,431,655,763 (so `3 · (m + 1) + 2` fits in 32 bits), and no more than the device's largest storage buffer allows. A draw range that runs past the end is refused, never clamped. Nothing read from a segment is used as an index without a mask or a cap, so hostile files can't read outside the buffers (the `gcode_bounds` fuzz target checks this).

**Palette:** 4752 bytes, laid out as the shader's uniform block and `VKRGCodePalette`: 256 line-type colours, 5 gradient stops, 16 tool colours, travel, marker, bed grid and background (each four floats), then one byte per line type, nonzero where it shows.

The vectors are [`spec/gcode/moves.json`](../spec/gcode/moves.json): each case is a move, its bytes, what's drawn for it and the value each numeric colouring reads, plus tool-colour and gradient cases. The Rust crate runs them (`tests/gcode_spec.rs`); GCodeKit's tests run the same file.

## Plate drawing: handles, highlights and the bed
What a platform hands the renderer to draw a plate's tools (`sampo3d_render.h`). Hit areas and drag rules stay with the platform's tool (above); these only say what's drawn.

- **Handle shapes** (`VKR_HANDLE_*`), each placed by a column-major matrix with a linear RGBA colour: arrow (+X, −0.5 … 0.5), ring (flat, radius 1 in XY), sphere (radius 0.5), cylinder (+X, −0.5 … 0.5, radius 0.5), cone (+X, base of radius 0.5 at −0.5, tip at 0.5), cube (−0.5 … 0.5), torus (radius 1 about +Z, tube radius 0.035). A move arm is a cylinder and a cone, a scale arm a cylinder and a cube, a turn handle a torus.
- **Handles draw in front of the scene** and hide each other by depth: their depth is squeezed into the front thousandth of the range (`HANDLE_DEPTH`, 0.001).
- **Highlights** (`vkr_scene_set_highlights`): triangles of 7 floats a vertex (x, y, z mm; r, g, b, a linear, straight alpha), blended after the opaque layers, hidden behind them, writing no depth. Each call replaces the last set; an empty set clears them; a count that isn't a multiple of three is refused. Footprints, lay-flat faces and similar overlays use them.
- **Bed style** (`VKRBedStyle`, `vkr_scene_set_bed_styled`): plate, minor line, major line and volume-edge colours, and `major_every` (every n-th line from the origin is major; 0: none). `vkr_bed_style_init` gives the defaults: plate (0.16, 0.17, 0.19), minor (0.26, 0.27, 0.30), major (0.416, 0.432, 0.48), volume (0.35, 0.37, 0.42), every 5th.
- **Vectors:** `rust/crates/sampo3d-render/tests/render.rs` draws them (`tools_plate`, compared on lavapipe) and checks that a handle shows over a mesh in front of it; `geometry.rs` checks shapes are unit-sized with outward normals.
