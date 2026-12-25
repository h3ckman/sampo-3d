# Sampo3D

Reading, making, fixing and showing 3D for iPhone, iPad and Mac, made for working on real objects (3D printing, CAD, scans): a 3D viewport with one camera model, touch, Apple Pencil, trackpad, mouse and keyboard controls that feel the same everywhere, and pluggable renderers; readers for common 3D files; and parametric generators on a geometry core. Swift, SwiftUI, MPL-2.0.

## Why
Apple's frameworks draw 3D well, but there's no maintained, open viewport for *working* in 3D on iPhone and iPad: SceneKit is deprecated, and RealityKit's camera controls are built for showing an object, not editing one. Sampo3D fills that gap: Z-up for fabrication, a fitted home view, orbit around the point under your finger, screen-space pan, zoom toward your fingers, inertia, standard views, Pencil that grabs while fingers navigate, and the same rules with a trackpad, mouse or keyboard.

## Shape
| Product | What | Depends on |
|---|---|---|
| `Sampo3D` | Camera, input, hit-testing and renderer protocols, overlays (view cube, axes, scale bar), menu commands, accessibility, saved view state | SwiftUI, UIKit/AppKit only; camera and gesture logic also builds on Linux |
| `Sampo3DFormats` | Readers for STL, OBJ (with MTL colours), PLY, 3MF (with the Production extension), glTF/GLB and USD into a plain mesh, in millimetres with Z up; writers for binary STL and 3MF (several objects, each placed, with metadata and a thumbnail) | The Rust readers and writers in `rust/` (an XCFramework, shared with Android); Model I/O for USD |
| `Sampo3DRealityKit` | A RealityKit renderer for meshes (`ModelScene`, `ModelSceneView`) with selection, move, rotate and scale handles, snapping and undo; `ModelViewer(url:)` | Sampo3D, Sampo3DFormats, RealityKit (iOS 18, macOS 15) |
| `Sampo3DRender`, `Sampo3DWGPU` | The wgpu renderer's Swift API (`RenderScene`, `RenderSurfaceView`), and a `ModelScene` drawn with it | The Rust library in `rust/` (VK-13, VK-14) |
| `Sampo3DField` | Photo to 3D's shared half: a model's triplane (decoded on the GPU or the CPU) or a ready density grid made into a closed, printable mesh (`PhotoMeshing.mesh`) | The Rust library in `rust/`; Sampo3DFormats |
| `Sampo3DGeometry` | Parts from settings: the generators (Name Keychain, Name Plate, Spacer, Round Holder, Box with Lid, Block, Basic Shape) on the geometry core (`Generators.build`, `Generators.check`); and the mesh tools that make a scan printable: repair, plane cut with a suggested base, decimate, scale, units, and `MeshRecipe` replay | The Rust library in `rust/`; Sampo3DFormats |
| `Sampo3DLicenses` | The license text of every third-party thing a release ships (`Sampo3DLicenses.notices()`), for an app to show offline | Nothing |

Other renderers plug in through `ViewportRenderer`. The wgpu renderer in `rust/` (forge D-56) also draws G-code, from the move buffer in [`docs/spec.md`](docs/spec.md), as SlicerKit's G-code preview does with it ([h3ckman/SlicerKit](https://github.com/h3ckman/SlicerKit)).

## Sample
[`Examples/ViewingModels`](Examples/ViewingModels): open a model, navigate it, arrange it on a plate, and share a snapshot or a USDZ.

## Used by
[Thingforge](https://thingforge.app) ("Thingforge: Make It Real"), an iPhone and iPad 3D-printing studio ([h3ckman/forge-ios](https://github.com/h3ckman/forge-ios)), and [SlicerKit](https://github.com/h3ckman/SlicerKit)'s G-code preview.

## Licence
[MPL-2.0](LICENSE). Contributions under the [Developer Certificate of Origin](CONTRIBUTING.md).
