# ``Sampo3DFormats``

Read the common 3D file formats into one plain mesh, in millimeters with Z up.

## Overview

``ViewportMesh`` reads STL, OBJ (with MTL colors), PLY, 3MF (with the Production extension),
glTF and GLB, and USD, and converts units and axes on the way in: printing formats are
millimeters and Z up unless the file says otherwise, glTF is meters and Y up, and USD carries
its own. ``ViewportReadOptions`` overrides either, and sets a triangle budget so a huge file
fails early instead of exhausting memory.

```swift
let mesh = try ViewportMesh(contentsOf: url)
for part in mesh.parts {
    print(part.name ?? "part", part.triangleCount)
}
```

The readers for STL, OBJ, PLY, 3MF, and glTF are Sampo3D's own, so they behave the same on
every platform, Linux included; USD is read with Model I/O on Apple platforms.

With the Rust library linked, it also writes: ``ViewportMesh/stlData(header:)`` gives binary
STL, and ``ThreeMFPackage`` a 3MF of several objects, each placed by its own transform, with
metadata and an optional thumbnail.

```swift
let stl = try mesh.stlData(header: "Thingforge part")
let plate = try ThreeMFPackage(objects: [ThreeMFObject(name: "Spacer", mesh: mesh)],
                               metadata: [ThreeMFMetadata(name: "Title", value: "Spacer")]).data()
```

## Topics

### Reading files

- ``ViewportMesh``
- ``ViewportReadOptions``
- ``ViewportFileFormat``
- ``ViewportFormatError``

### Units and axes

- ``ViewportUnit``
- ``ViewportUpAxis``

### Writing files

- ``ThreeMFPackage``
- ``ThreeMFObject``
- ``ThreeMFTransform``
- ``ThreeMFMetadata``
- ``ViewportWriteError``
