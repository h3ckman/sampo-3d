# ``Sampo3DField``

Photo to 3D's shared half: a model's triplane, or a ready density grid, made into a closed,
printable mesh, the same on every platform.

## Overview

A photo-to-3D model such as TripoSR runs its big stages on the platform (Core ML on iOS) and
hands over a **triplane**: three feature planes at right angles, about 1 MB, that describe the
object's shape. ``PhotoMeshing`` takes it from there in Sampo3D's Rust core:

1. **Decode:** the model's small decoder answers how solid the object is at every point of a
   grid (256³ by default), on the GPU (a wgpu compute shader, 16-bit where the GPU can) or on
   the CPU.
2. **Extract:** marching cubes over the grid padded with empty space, so the surface always
   closes.
3. **Make printable:** scaled to the height asked for, repaired, cut flat at the base, and
   centered on the bed.

```swift
let (mesh, report) = try await PhotoMeshing.mesh(
    triplane: .values(planes, channels: 40, rows: 64, columns: 64),
    decoder: decoderManifest,
    options: PhotoMeshOptions(heightMM: 80))
print(report.isClosed, report.triangleCount, report.decoder, report.decodeDuration)
```

A backend whose decoder is too big for the GPU hands over a grid instead:
``PhotoMeshing/mesh(grid:options:)``.

The inputs are Sampo3D's formats, each a JSON manifest with a safetensors sidecar beside it:
`spec/formats/triplane.schema.json`, `triplane-decoder.schema.json` and
`field-grid.schema.json`.

### Without a copy

On Apple silicon, Core ML, the GPU and the CPU share one memory, so the model's output can
reach Sampo3D without being copied (h3ckman/sampo-3d#94). Hand it over as
``PhotoTriplaneBuffer`` or ``PhotoGridBuffer`` instead of `[Float]` values: Sampo3D borrows the
memory for one call, reads it in place, and keeps nothing after the call returns. Don't write
into it until then.

1. Give Core ML the renderer's GPU: set the model's `MLModelConfiguration.preferredMetalDevice`
   to `RenderContext.shared?.metalDevice`. The decoder runs on that device too, inside the
   renderer's GPU memory budget, and a buffer from another device is refused.
2. Make the output's buffer yourself, `device.makeBuffer(length:options: .storageModeShared)`,
   wrap its `contents()` as an `MLMultiArray(dataPointer:shape:dataType:strides:deallocator:)`,
   and pass that in `MLPredictionOptions.outputBackings`, so Core ML writes straight into it.
3. Mesh it with ``PhotoTriplaneBuffer/metalBuffer(_:offset:sampleType:channels:rows:columns:radius:)``:
   the GPU decoder binds the buffer itself.

```swift
guard let output = device.makeBuffer(length: 3 * 40 * 64 * 64 * 4, options: .storageModeShared) else { return }
// … Core ML writes the triplane into `output` …
let (mesh, report) = try await PhotoMeshing.mesh(
    triplane: .metalBuffer(output, sampleType: .float32, channels: 40, rows: 64, columns: 64),
    decoder: decoderManifest,
    options: PhotoMeshOptions(heightMM: 80))
```

An IOSurface-backed `MLMultiArray` (`MLMultiArray(pixelBuffer:shape:)`, 16-bit, which Apple
says avoids a copy to and from some compute units) is bound in place too, through
``PhotoTriplaneBuffer/multiArray(_:radius:)``, as long as its rows aren't padded. Any other
`MLMultiArray` is read in place on the CPU and uploaded to the GPU once. 16-bit numbers go in as
they are, widened exactly as they're read, so they mesh exactly as the same numbers widened
first.

What it saves, measured on a Mac (`rust/crates/sampo3d-bench/runs/2026-12-23-mac15-10-zero-copy`):
reading a 256³ grid in place keeps 61 MB (32-bit) and 67 MB (16-bit) off the peak, inside
Sampo3D alone; the copying path also copies it in Swift, once more per copy. TripoSR's 2 MB
triplane saves 5 MB. Time is the same within the run's noise: copying is fast; the memory is
the point.

## Topics

### Meshing

- ``PhotoMeshing``
- ``PhotoTriplane``
- ``PhotoTriplaneBuffer``
- ``PhotoGridBuffer``
- ``PhotoSampleType``
- ``PhotoGridQuantity``
- ``PhotoMeshOptions``
- ``PhotoDecoderChoice``

### Results

- ``PhotoMeshReport``
- ``PhotoMeshError``
