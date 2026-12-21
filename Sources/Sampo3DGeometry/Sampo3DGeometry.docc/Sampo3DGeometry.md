# ``Sampo3DGeometry``

Make parts from settings: Sampo3D's generators and geometry core, from Swift.

## Overview

A generator is a parametric part written once in Rust, in Sampo3D's geometry core, and
described as data by its manifest (forge `spec/generator.schema.json`): what it's called, and
its settings as a JSON Schema object. Its values are a plain JSON object, the same one the
settings form, the AI, presets and saved runs use, so ``GeneratorValues`` crosses into the core
as JSON and a new generator never changes this API.

```swift
let manifests = Generators.all
let findings = await Generators.check("spacer", values: ["height": 10])
let result = try await Generators.build("spacer", values: ["height": 10],
                                        context: GeneratorContext(printer: .init(nozzle: 0.4)))
for part in result.parts {
    print(part.id, part.stats.volume, part.stats.isWatertight)
}
```

Builds run off the main actor on a thread of their own. Cancelling the task stops the build at
its next step, so an editor can drop a stale build as soon as a value changes. Every part the
core makes is closed and manifold.

The shipped generators: Name Keychain (`text-keychain`), Name Plate (`name-plate`), Spacer
(`spacer`), Round Holder (`round-holder`), Box with Lid (`box-with-lid`, two parts: `box` and
`lid`), Block (`block`) and Basic Shape (`basic-shape`: a box, cylinder, tube, hexagonal prism,
cone or pyramid).

The mesh tools make a scan printable, on `ViewportMesh`: repair, a plane cut for
a flat base with a suggested plane, decimation, uniform scale, units and centering, and
``MeshRecipe``, which records those steps and replays them in the core, so a saved scan rebuilds
the same.

```swift
// The scan's own numbers (meters, Y up), since converted(from:) converts them.
let scan = try ViewportMesh(contentsOf: url, options: .unconverted)
let (repaired, report) = try await scan.converted(from: .objectCapture).repaired()
let small = try await repaired.decimated(to: 200_000)
let (printable, _) = try await small.cut(by: try await small.suggestedBase())
let model = try printable.centeredOnBed()
```

A recipe's source is read the same way, with `.unconverted`, before ``MeshRecipe/apply(to:)``.

The library is part of Sampo3D's one Rust XCFramework; without it (Linux, or a package
pinned to a release from before it) this module isn't there.

## Topics

### Generators

- ``Generators``
- ``GeneratorManifest``
- ``GeneratorFont``

### Values and context

- ``GeneratorValues``
- ``GeneratorValue``
- ``GeneratorContext``

### Results

- ``GeneratorResult``
- ``GeneratorPart``
- ``GeneratorStats``
- ``GeneratorFinding``
- ``GeneratorError``

### Mesh tools

- ``MeshHealth``
- ``RepairOptions``
- ``RepairReport``
- ``MeshPlane``
- ``CutReport``
- ``MeshAxis``
- ``SourceUnits``
- ``MeshToolError``

### Recipes

- ``MeshRecipe``
- ``MeshOperation``
- ``ScaleReference``
