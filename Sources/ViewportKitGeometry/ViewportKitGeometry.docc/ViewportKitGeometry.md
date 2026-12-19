# ``ViewportKitGeometry``

Make parts from settings: ViewportKit's generators and geometry core, from Swift.

## Overview

A generator is a parametric part written once in Rust, in ViewportKit's geometry core, and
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

The library is part of ViewportKit's one Rust XCFramework; without it (Linux, or a package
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
