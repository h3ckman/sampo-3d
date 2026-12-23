# Reading within a memory budget

What reading and drawing a big model costs, and the options that lower it.

## Overview

Memory limits are tightest where big models are opened: a Quick Look extension, a thumbnail
extension, a phone. Sampo3D doesn't guess a device's budget; each option below is a choice the
caller makes, and each has a known cost. The figures are the heap's peak growth (malloc's
bytes in use, Swift's and Rust's alike) while reading a binary STL of a closed sphere,
measured by the package's `MemoryTests` alone (`SAMPO3D_MEASURE_MEMORY=1 swift test --filter
MemoryTests`) in a Debug build on a Mac with the Rust readers, on 2026-12-22.

The GPU memory the renderer uses has a budget of its own, capped on iOS by the app's process
limit: Sampo3DRender's article "The GPU memory budget".

### A full read

``ViewportMesh/init(contentsOf:options:)`` with the default options keeps the file's
triangles exactly, with a normal for every corner. Read from a URL, a binary STL streams from
the file, so its bytes are never held whole, and the mesh crosses from the readers a few
megabytes at a time. The mesh itself is the floor: an STL is three unshared corners a
triangle, and each `SIMD3<Float>` is 16 bytes, so positions and normals are 96 bytes a
triangle and indices 12 more.

| Triangles | 0.6.0 | Now | Without normals |
|---|---|---|---|
| 100,000 | 30 MB | 19 MB | 6 MB |
| 300,000 | 75 MB | 49 MB | 11 MB |
| 1,000,000 | 285 MB | 152 MB | 39 MB |

### Without normals

``ViewportReadOptions/readsNormals`` off leaves every part's normals out; renderers shade the
part flat, per triangle, which is how an STL's normals look anyway. An STL's corners that are
the same point become one vertex, so a closed mesh keeps about one vertex for every two
triangles: about 20 bytes a triangle instead of 108.

### A preview

``ViewportReadOptions/targetTriangleCount`` reduces a bigger mesh to at most about that many
triangles by vertex clustering: every corner moves to the average of the corners in its cell
of a grid over the part, and triangles that collapse are dropped. The shape and size stay,
within a cell; fine detail goes. The reduced part is indexed and has no normals, and
``ViewportMesh/reducedFrom`` keeps the file's own triangle count.

A binary STL read from a URL is reduced as it streams, so neither its bytes nor its full mesh
is ever held: one pass for the bounds, then one a try, with fewer cells each time until the
result fits. A million-triangle STL reads to a 150,000-triangle target (138,598 triangles)
with a peak of 11 MB. Other formats are read whole first, then reduced, so their peak is a
full read's.

```swift
let options = ViewportReadOptions(targetTriangleCount: 150_000)
let preview = try ViewportMesh(contentsOf: url, options: options)
let isReduced = preview.reducedFrom != nil
```

### Pictures

``ViewportSnapshot`` draws on the CPU at 20 bytes a sample. Its default 2×2 supersampling is
80 bytes an output pixel while it draws: 121 MB of buffers for a 1200-pixel square, and a
measured peak of 133 MB drawing a 100,000-triangle sphere (182 MB in 0.6.0).
``ViewportSnapshot/Sampling/single`` takes a quarter of the buffers, with jagged edges (46 MB
measured), and `rowsPerStrip` draws the same image a few rows at a time, for the memory of
one strip (24 MB in 64-row strips).
``ViewportSnapshot/workingBytes(width:height:sampling:rowsPerStrip:)`` gives the figure for
any size.

### On the GPU

Sampo3DRender's `RenderMesh` holds 12 bytes a vertex of positions, 12 of normals and 4 an
index on the GPU, and keeps no copy on the CPU. A mesh bigger than the GPU's largest buffer
fails with an error that names its size and the limit.
