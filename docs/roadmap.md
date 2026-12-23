# Roadmap

- [ ] The first version ([`plans/first-version.md`](plans/first-version.md), sampo-3d#1): 0.1.0 and 0.2.0 released; the Swift readers' removal and adoption remain
- [ ] The geometry core replaces the app's own (sampo-3d#55, forge G2 and G7): the five parity generators, the mesh tools with `MeshRecipe` replay, and the STL and 3MF writers are in; released, then forge-ios retires PartMaker, `ShapeRecipe` and MeshKit
- [ ] Photo to 3D's shared half (sampo-3d#72, forge#336): the input formats, the decoder on the CPU and the GPU, closed meshing and the printable chain are in, with parity against TripoSR's golden outputs; the release remains
- [ ] Forge adopts it: SlicerKit's G-code preview, forge-ios's Workspace, Quick Look and AR (forge `docs/plans/shared-viewport.md`)
- [ ] Viewing tools: measure, section planes, exploded view, compare two versions
- [ ] Analysis overlays on the GPU (overhangs, thin walls), print simulation hooks
- [ ] visionOS; a Kotlin implementation against the same spec
