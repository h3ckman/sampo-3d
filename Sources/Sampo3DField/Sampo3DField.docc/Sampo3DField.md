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

## Topics

### Meshing

- ``PhotoMeshing``
- ``PhotoTriplane``
- ``PhotoMeshOptions``
- ``PhotoDecoderChoice``

### Results

- ``PhotoMeshReport``
- ``PhotoMeshError``
