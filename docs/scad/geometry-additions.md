# What the SCAD engine needs from the geometry core ([h3ckman/ViewportKit#38](https://github.com/h3ckman/ViewportKit/issues/38))

**Status:** Proposed (S0), for S1 to build · **Updated:** 2026-12-19

Each operation the SCAD engine needs that `viewportkit-geometry` doesn't have on `feat/generators` (`aa71c3a`), with:
- the behaviour to match, in our own words from the manual (the [clean room](clean-room.md)), and the fixture or probe that pins down what the manual leaves open;
- the phase that needs it (forge `docs/plans/scad-engine.md` §4 and its support matrix);
- how the pinned kernel, `h3ckman/manifold-rust` at `8eb0202`, supports it.

The plan's gap table (§2) is the summary; this is the detail.

## Ground rules for every addition
- **Types at the boundary** (the plan's AD-4): new public functions take `Point3` (`[f64; 3]`), `Size3` (`[f64; 3]`) and `Affine3` (`[[f64; 4]; 3]`, three rows of four), small named types in `viewportkit-geometry`. Kernel types (`Mat3x4`, `Vec3`, `CrossSection`, `MeshGL`) stay inside the crate.
- **Fragment counts come from the caller.** The SCAD evaluator works out each count from `$fn`, `$fa` and `$fs` and passes it in. Nothing here falls back to [`DEFAULT_SEGMENTS`](../../rust/crates/viewportkit-geometry/src/lib.rs) on the SCAD path, and nothing uses the kernel's `Quality`, a process-wide setting behind a lock that two builds would share.
- **Rotations** are built from the kernel's `sind` and `cosd`, so multiples of 90° stay exact (AD-5).
- **Failure is carried, never panicked:**
  - bad numbers make a failed `Solid` or `Shape`, as today;
  - what OpenSCAD reports as a warning becomes a finding the evaluator emits;
  - long operations check for cancellation.
- **The evaluator decides; the core builds.** The core takes resolved numbers. Argument rules (which names, which defaults) are the evaluator's.

## S1: the first slice
### Affine transforms (`multmatrix`, `rotate(a, v)`, shears)
- **Behaviour:**
  - The matrix has three rows of four: each vertex `[x, y, z, 1]` is multiplied by it, so the fourth column translates.
  - A fourth row, if given, is ignored, and missing entries count as zero.
  - A matrix with a negative determinant mirrors, so the result's winding must be turned back outward.
  - A singular matrix (determinant 0) flattens the solid; what OpenSCAD then does is pinned by fixture 35 and later probes.
- **Today:** only `translate`, `rotate([x, y, z])`, `scale` and `mirror`.
- **Kernel:** `Manifold::transform(&Mat3x4)` takes any affine map and handles a negative determinant. `CrossSection` has `translate`, `rotate`, `scale` and `mirror`, but no general 2D affine map; `warp` (which re-unions its output) can carry one.
- **Add:**
  - `Solid::transform(Affine3)`;
  - `Shape::transform` over the matrix's X and Y rows and columns, through `warp`, checked by fixtures;
  - `Affine3` constructors for rotation about X, Y and Z, and about an axis, from `sind` and `cosd`.

### `resize`
- **Behaviour:**
  - Scales the child so its bounding box takes the new size on each axis whose new size isn't 0.
  - An axis given as 0 keeps its size, unless `auto` is true for that axis; then it scales by the same factor as the first axis that was given.
  - `auto` is one boolean for all axes, or one per axis.
- **Today:** `bounds_f64` and `scale` are enough.
- **Kernel:** `bounding_box` and `scale`.
- **Add:** `Solid::resize(Size3, [bool; 3])` and the same on `Shape`, so the rule lives in one place. How a zero-size axis of the child behaves goes to fixture 36.

### OpenSCAD's spheres
- **Behaviour:** the manual says only that a sphere's resolution follows its radius and `$fn`, `$fa`, `$fs`. How its rings are placed isn't documented: fixture 26 measures volumes and bounds at `$fn` 3 to 12 and 30, and at default fragments, small and large.
- **Today:** `sphere_segments` subdivides an octahedron, rounding the count up to a multiple of 4, so its volume is not OpenSCAD's.
- **Kernel:** `Manifold::sphere` is the same octahedron. Our own ring layout goes through `from_mesh_gl`, since the rings form a closed, convex mesh.
- **Add:** `Solid::sphere_rings(radius, fragments)`, a ring layout fitted to fixture 26's numbers and documented as observed.

### Circles, cylinders and cones with exact fragment counts
- **Behaviour:**
  - A circle is an inscribed polygon with a corner on +X.
  - A cylinder or cone uses the count for its larger radius.
  - A cone may end in a point at either end.
  - `center` puts the middle of its height at Z = 0.
- **Today:** `Shape::circle_segments` and `Solid::cylinder_segments` take a count and put a vertex on +X (the kernel's circle uses `sind` and `cosd`).
- **Kernel:** `Manifold::cylinder_centered` and `CrossSection::circle`.
- **Add:** nothing new beyond a `center` argument, which the evaluator can also do with a `translate`. Fixture 27 checks every form.

### `offset` with `r`, `delta` and `chamfer`
- **Behaviour:**
  - `r` grows or shrinks the outline as if a circle of that radius rolled around it, rounding corners. Its arcs follow the fragment rules at radius `|r|`.
  - `delta` moves each edge out or in by that distance, keeping sharp corners. Where the inward outline would cross itself, nothing is made.
  - `chamfer = true` with `delta` cuts each corner off with one straight edge instead.
  - Fragments don't affect `delta`.
- **Today:** `Shape::offset(delta, Join)` has `Round` with 96 segments, `Miter` at a fixed limit of 2, and `Square`.
- **Kernel:** `CrossSection::offset_with_params(delta, join, miter_limit, circular_segments)` with Square, Round, Miter and Bevel joins. For Round, the count sets the arc tolerance exactly.
- **Add:** `Shape::offset_with(delta, OffsetJoin)`, with:
  - `Round { segments }`;
  - `Miter { limit }`, with a limit large enough that `delta` never cuts a corner;
  - `Chamfer`, either Square or Bevel, whichever fixture 23's areas match.

### `linear_extrude` details
- **Behaviour:**
  - `height`, with `center` putting the middle at Z = 0.
  - `twist` in degrees is left-handed: positive turns clockwise seen from above.
  - `slices` is the number of layers. Without it, a twisted extrusion takes a count from the fragment rules.
  - `scale` is a number or `[x, y]` for the top, and 0 makes a point.
  - Only the shape's projection on XY counts.
- **Today:** `extrude_with(height, Extrude { twist_degrees, scale_top, divisions })`, with twist counter-clockwise.
- **Kernel:** `Manifold::extrude(polygons, height, n_divisions, twist, scale_top)`.
- **Add:** nothing in the core. The evaluator:
  - negates the twist;
  - maps `slices` to `divisions` (whether one less, fixture 29's vertex counts show);
  - centers with `translate`.

  Fixture 29 checks slices, twist direction and scale to a point. 2026.11's `v` and `segments` wait until a corpus file uses them.

### `rotate_extrude` with `angle`
- **Behaviour:**
  - The 2D shape, read as X = radius and Y = height, is swept about Z.
  - With `angle`, the sweep starts at +X and turns that many degrees, a negative angle clockwise. Without it, a full turn starts at 180°, which moves the vertices, though not the volume.
  - A shape that crosses the Y axis is an error with a warning, and nothing is made. A shape wholly at negative X is allowed.
- **Today:**
  - `revolve_with(degrees, segments)` starts at +X;
  - it refuses negative angles;
  - it silently cuts away what lies at negative X.
- **Kernel:** `Manifold::revolve(polygons, segments, degrees)`.
- **Add:** `Shape::revolve_from(start_degrees, sweep_degrees, segments)`, which:
  - takes a negative sweep, as a mirrored positive one;
  - reports a shape that crosses the axis as an error, not a cut;
  - mirrors a shape at negative X.

  How OpenSCAD counts fragments for a part turn is pinned by fixture 30.

### `minkowski`, in 3D and 2D
- **Behaviour:**
  - The Minkowski sum of all the children, left to right.
  - The second child's origin is the reference point, so an off-center child shifts the result.
  - Non-convex children are allowed, at a cost.
- **Today:** missing.
- **Kernel:**
  - 3D: `Manifold::minkowski_sum`, with `minkowski_sum_with_progress` for cancellation and progress, and `try_dilate_by_convex` as a fast path when one side is convex.
  - 2D: `CrossSection::minkowski_sum`. It's a Rust addition with no C++ reference to match, and its per-pair results overlap, so it needs a union after.
- **Add:**
  - `Solid::minkowski_all(&[Solid], &CancelFlag)`, convex fast path first, then the general sum, with a cancellation check between children;
  - `Shape::minkowski_all`, with its union.

  Fixture 32 and the first-slice models (Gridfinity, YAPP, Round-Anything) pin the volumes.

### `hull` of mixed children
- **Behaviour:**
  - One convex hull of all the children.
  - 2D children are hulled as their XY shadow, giving a 2D result.
  - 2D and 3D children mixed in one `hull` is a case the manual doesn't cover; fixture 41 observes mixing in general.
- **Today:** `Solid::hull_all`, `Solid::hull_points`, `Shape::hull_all`.
- **Kernel:** `Manifold::hull_manifolds` and `hull`; `CrossSection::hull_cross_sections` and `hull_points`.
- **Add:** `Shape::hull_points(&[[f64; 2]])`, for comprehension-built hulls. Mixing is the evaluator's, once fixture 41 shows the rule.

### `polyhedron`: validation and repair
- **Behaviour:**
  - Points, and faces given as lists of point indices, clockwise seen from outside, the reverse of ours.
  - A face may have more than three points. If they aren't in one plane, the face is split into triangles.
  - Real files bring repeated points, faces the wrong way round, solids wound inside out, and meshes that aren't closed or are self-intersecting.
- **Today:**
  - `Solid::from_mesh` welds, turns an inside-out mesh outward, and refuses anything not watertight (`NotManifold`);
  - it takes no polygon faces.
- **Kernel:**
  - `from_mesh_gl` for clean input;
  - `from_mesh_gl_robust` keeps closed, orientable but non-manifold input as a triangle soup the robust boolean engine can cut;
  - the kernel's polygon triangulation for planar faces.
- **Add:** `Solid::from_polyhedron(&[Point3], &[Vec<u32>]) -> (Solid, Vec<Repair>)`, in this order:
  1. reverse each face to our winding;
  2. drop faces with fewer than three distinct points, and weld repeated points;
  3. triangulate each face in its best-fit plane;
  4. turn a solid wound inside out as a whole the right way round;
  5. try `from_mesh_gl`;
  6. on `NotManifold`, try `from_mesh_gl_robust`;
  7. report each repair as a finding.

  An index out of range fails with a finding, never a panic. Fixture 28 and threads-scad's bolt pin it down. The degenerate corpus (AD-9) grows from here.

### Colours through booleans
- **Behaviour:**
  - `color` takes a name, hex (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`) or a vector, with an optional `alpha`.
  - Faces made by a difference's cutter take the cutter's colour, as marble-run's cutaway needs. Fixture 38 shows it in a 3MF once the job exports one.
- **Today:** a `Solid` has no colour, and `to_mesh` gives one mesh.
- **Kernel:** `as_original` and `original_id` tag each input. MeshGL's `run_original_id` says which input each run of triangles came from, through booleans.
- **Add:**
  - a colour table per build, keyed by original ID;
  - `Solid::to_meshes_by_original()`, so parts group by colour;
  - `GeneratorPart` gains a colour (AD-3).

### Text in Liberation fonts
- **Behaviour:**
  - `size` sets roughly the height of a capital letter, through a historic factor the manual describes as a kept mistake. `em` sets the em square.
  - `halign`, `valign` and `spacing`.
  - Curves are cut by the fragment rules, only roughly as circles are.
  - The default font is Liberation Sans.
- **Today:**
  - `viewportkit-text` shapes with rustybuzz and sizes by cap height;
  - curves are cut by chord error;
  - no Liberation font is bundled.
- **Kernel:** none needed; the outlines become a `Shape`.
- **Add:**
  - Liberation Sans, Serif and Mono, OFL-1.1, in `third_party/fonts` (plan decision 7);
  - a size mode that matches OpenSCAD's, fitted to fixture 24's areas and bounds;
  - curve flattening by fragment count.

  YAPP's box is the first-slice check.

### Solids that touch along an edge
- **Behaviour:** OpenSCAD's own output for the first-slice Gridfinity bin (`corpus/gridfinity-bin-2x2`, oracle run 1) is one piece, but 8 of its 20,494 edges are shared by four triangles once equal positions are welded. Parts of the bin touch along an edge, and OpenSCAD keeps them as they are rather than merging or separating them.
- **Today:**
  - `Solid::from_mesh` refuses such a mesh as `NotManifold`;
  - `Mesh::is_watertight`, which `scad-measure` reports, calls it not watertight.
- **Kernel:** a Manifold result can hold coincident positions as separate vertices, so the kernel itself is fine. The trouble starts when its output is welded by position, by an STL writer or by us.
- **Add:**
  - export and measure per vertex index, not by welded position, so a solid that touches itself stays manifold;
  - make the conformance runner compare pieces and volume, which agree, and report watertightness separately, since OpenSCAD's own STL fails it;
  - add an edge-touching case to the degenerate corpus (AD-9).

### Top level and modifiers
- **Behaviour:**
  - Top-level objects are one implicit union.
  - `*` drops a subtree, and `!` renders only its own.
  - `#` and `%` matter only in preview. In a final render `#` keeps its subtree and `%` drops it from the result.
  - `render()` changes nothing.
  - Fixtures 37, 39, 40 and 40b pin each down.
- **Today and kernel:** union batches exist.
- **Add:** nothing in the core: the plan keeps top-level objects as separate parts until export (AD-4).

## S4 and later
### `projection`
- **Behaviour:**
  - `projection()` is the 2D shadow of a solid on XY.
  - `projection(cut = true)` is its section by the plane Z = 0.
- **Kernel:** `Manifold::project` and `Manifold::slice(height)`, both returning a clean `CrossSection`.
- **Add:** `Solid::project() -> Shape` and `Solid::slice(z) -> Shape`. Phase S4.

### `surface`
- **Behaviour:**
  - A height map from a text grid or a PNG. A PNG's grey comes from its linear luminance, scaled to 0–100.
  - `center` and `invert`.
  - The grid's orientation is observed.
- **Add:** the generators' G6 height map; S4.

### `import`
- **Behaviour:**
  - STL, OFF, 3MF, OBJ and AMF meshes, relative to the file.
  - A multi-object 3MF is one object.
  - SVG and DXF as 2D, with units and layers.
- **Kernel:** `viewportkit-formats` reads; `from_mesh_gl_robust` takes untidy meshes.
- **Add:**
  - a mesh import with the same repair path as `polyhedron`;
  - 2D import later.

  S4.

### 2026.11 additions
- **`fill()`:** removes holes, keeping the outline (`Shape::fill`, from the outer contours).
- **`roof()`:** experimental upstream.
- **`textmetrics()`, `fontmetrics()`:** the evaluator's, from `viewportkit-text`.
- **New extrusion parameters:** `v`, `segments`, `start`.

Each comes when a corpus file uses it (AD-5).

## What isn't needed
- **`render`'s and `polyhedron`'s `convexity`:** preview hints only.
- **CGAL behaviour:** the oracle runs Manifold, the plan's target.
