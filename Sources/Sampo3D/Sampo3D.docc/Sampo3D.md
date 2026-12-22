# ``Sampo3D``

A 3D viewport for iPhone, iPad, and Mac: one camera, and touch, Apple Pencil, trackpad, mouse,
and keyboard controls that feel the same in every view.

## Overview

Sampo3D holds what every 3D view of a real object needs apart from the drawing: a Z-up
turntable camera with a home view fitted to the visible part of the screen, the rules for what
each gesture does, and overlays that follow the camera. Renderers plug in: a RealityKit scene
for meshes, a Metal renderer for toolpaths, anything that can draw from a camera.

```swift
import Sampo3D

struct PartView: View {
    let renderer: PartRenderer          // adopts ViewportRenderer
    @State private var camera: ViewportCamera?

    var body: some View {
        ViewportView(camera: $camera, renderer: renderer) { _ in
            PartMetalView(renderer: renderer)
        } overlay: { viewport in
            ViewportStandardOverlays(viewport)
        }
    }
}
```

- ``ViewportCamera`` is the camera: millimeters, Z up, `Codable`, with conversions between
  screen points and the world.
- ``ViewportInput`` is the gesture layer's rules, free of any UI framework, so they behave the
  same everywhere and run in tests on Linux. `docs/spec.md` in the repository states them, with
  test vectors other implementations can run.
- A renderer adopts ``ViewportRenderer``; content that can be picked and dragged adopts
  ``ViewportManipulating``, and ``ViewportDragTarget`` decides what each drag grabs.
- ``ViewportView`` puts it on screen with UIKit gesture recognizers on iPhone and iPad, AppKit
  events on the Mac, and SwiftUI overlays such as ``ViewCube``, ``AxisIndicator``, and
  ``ScaleBar``.

## Topics

### Essentials

- ``ViewportView``
- ``ViewportProxy``
- ``ViewportCamera``

### Overlays and commands

- ``ViewportStandardOverlays``
- ``ViewCube``
- ``AxisIndicator``
- ``ScaleBar``
- ``ViewportCommands``

### Configuring viewports

- ``ViewportOptions``
- ``SwiftUICore/View/viewportOptions(_:)``
- ``SwiftUICore/View/viewportObscuredInsets(_:)``
- ``SwiftUICore/View/viewportAccessibilityLabel(_:)``

### Gestures

- ``ViewportInput``
- ``ViewportInertia``

### Renderers and content

- ``ViewportRenderer``
- ``ViewportHitTesting``
- ``ViewportManipulating``
- ``ViewportHit``
- ``ViewportDragTarget``
- ``ViewportDragPrecision``

### Geometry

- ``ViewportBounds``
- ``ViewportRay``
- ``ViewportInsets``
