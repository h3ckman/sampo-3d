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

A 3MF's parts each carry their ``ViewportMesh/BuildItem``: the item's place in the build and
its transform. ``ViewportMesh/placedItems`` gives one object per build item, however many
components it's made of, and ``ViewportReadOptions/appliesBuildTransforms`` off keeps each
item's transform apart from its mesh, to reopen a plate as it was written.

```swift
let plate = try ViewportMesh(contentsOf: url, options: ViewportReadOptions(appliesBuildTransforms: false))
for placed in plate.placedItems {
    print(placed.item.index, placed.item.transform.values, placed.parts.count)
}
```

A big model can be read within a memory budget: ``ViewportReadOptions/readsNormals`` off
shares an STL's corners, and ``ViewportReadOptions/targetTriangleCount`` reduces a model to a
preview while a binary STL streams from the file. <doc:ReadingWithinAMemoryBudget> gives what
each choice costs.

```swift
let preview = try ViewportMesh(contentsOf: url, options: ViewportReadOptions(targetTriangleCount: 150_000))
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

### Memory

- <doc:ReadingWithinAMemoryBudget>
- ``ViewportSnapshot``
- ``ViewportSnapshot/Sampling``

### 3MF build items

- ``ViewportMesh/BuildItem``
- ``ViewportMesh/PlacedItem``

### Units and axes

- ``ViewportUnit``
- ``ViewportUpAxis``

### Writing files

- ``ThreeMFPackage``
- ``ThreeMFObject``
- ``ThreeMFTransform``
- ``ThreeMFMetadata``
- ``ViewportWriteError``
