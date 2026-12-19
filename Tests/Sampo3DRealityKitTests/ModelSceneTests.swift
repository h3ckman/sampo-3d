// SPDX-License-Identifier: MPL-2.0
import Foundation
import simd
import Testing
import Sampo3D
import Sampo3DFormats
@testable import Sampo3DRealityKit

let size = CGSize(width: 800, height: 600)
let volume = ViewportBounds(min: .zero, max: SIMD3(235, 235, 250))

/// A 20 mm cube as a mesh.
func cube(_ edge: Float = 20) -> ViewportMesh {
    let v: [SIMD3<Float>] = [SIMD3(0, 0, 0), SIMD3(1, 0, 0), SIMD3(1, 1, 0), SIMD3(0, 1, 0),
                             SIMD3(0, 0, 1), SIMD3(1, 0, 1), SIMD3(1, 1, 1), SIMD3(0, 1, 1)].map { $0 * edge }
    let t: [UInt32] = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7]
    return ViewportMesh(parts: [.init(positions: v, indices: t)], format: .stl)
}

func close(_ a: Float, _ b: Float, _ tolerance: Float = 1e-3) -> Bool { abs(a - b) < tolerance }

@Suite("Model scene")
@MainActor
struct ModelSceneTests {
    let scene = ModelScene(stage: volume)
    let input = ViewportInput()
    let id: ModelObject.ID
    /// The whole plate in view, as most of these tests drag from.
    static let plateView = ViewportCamera.home(fitting: volume, focus: SIMD3(117.5, 117.5, 62.5), in: size)

    init() {
        id = scene.add(cube(), name: "Cube")
        scene.setViewSize(size)
        input.viewSize = size
        input.renderer = scene
        input.setContent(scene)
        input.reduceMotion = true
        input.setCamera(Self.plateView)
    }

    var camera: ViewportCamera { input.displayedCamera }
    func onScreen(_ p: SIMD3<Float>) -> CGPoint { camera.project(p, in: size)!.point }
    var cubeCenter: CGPoint { onScreen(SIMD3(117.5, 117.5, 10)) }

    @Test("Objects land centered on the plate, resting on it, selected; the home view frames them")
    func adding() {
        let box = scene[id]!.bounds
        #expect(close(box.center.x, 117.5) && close(box.center.y, 117.5) && close(box.min.z, 0))
        #expect(scene.selection == id)
        let framed = scene.bounds!
        #expect(close(framed.size.x, 30) && close(framed.size.y, 30) && close(framed.size.z, 20), "the cube with 5 mm around it")
        #expect(close(framed.center.x, box.center.x) && close(framed.min.z, 0) && scene.homeFocus == nil)
        #expect(scene.camera == Self.plateView, "the renderer was told where to draw from")
        #expect(input.home.distance < Self.plateView.distance / 3, "home is close to the cube")
    }

    @Test("An empty plate frames the build volume; moving an object doesn't move the home view")
    func homeView() {
        let framed = scene.bounds
        scene.setTransform(ModelTransform(translation: SIMD3(150, 100, 0)), of: id)
        #expect(scene.bounds == framed)
        scene.remove(id)
        #expect(scene.bounds == volume && scene.homeFocus!.z == 62.5)
    }

    @Test("Picking finds the cube's surface; empty space finds nothing")
    func picking() {
        let hit = scene.object(at: cubeCenter, camera: camera, in: size)
        #expect(hit?.id == id)
        #expect(hit.map { $0.point.y < 107.6 && $0.point.y > 107.4 } == true, "the front face")
        #expect(scene.object(at: CGPoint(x: 5, y: 5), camera: camera, in: size) == nil)
    }

    @Test("Dragging the selected cube moves it across the plate in whole millimeters, and undo puts it back")
    func dragObject() {
        input.dragBegan(.touch, at: cubeCenter, location: cubeCenter)
        input.dragChanged(.touch, to: CGPoint(x: cubeCenter.x + 63, y: cubeCenter.y))
        input.dragEnded(.touch)
        let moved = scene[id]!.transform.translation
        #expect(moved.x > 125 && close(moved.x - 117.5, (moved.x - 117.5).rounded()) && close(moved.y, 117.5) && moved.z == 0)
        #expect(scene.canUndo)
        input.undoTapsEnabled = true
        input.multiFingerTap(touches: 2)
        #expect(close(scene[id]!.transform.translation.x, 117.5))
        input.multiFingerTap(touches: 3)
        #expect(close(scene[id]!.transform.translation.x, moved.x))
    }

    @Test("The Pencil snaps finely, ⇧ turns snapping off, and a cancelled drag puts it back")
    func snapping() {
        input.dragBegan(.pencil, at: cubeCenter, location: cubeCenter)
        input.dragChanged(.pencil, to: CGPoint(x: cubeCenter.x + 7, y: cubeCenter.y))
        let fine = scene[id]!.transform.translation.x - 117.5
        #expect(close(fine * 10, (fine * 10).rounded()))
        input.dragChanged(.pencil, to: CGPoint(x: cubeCenter.x + 7, y: cubeCenter.y), snapping: false)
        input.dragEnded(.pencil, cancelled: true)
        #expect(close(scene[id]!.transform.translation.x, 117.5))
        #expect(!scene.canUndo)
    }

    @Test("The X arrow moves along X only; the ring turns in 15° steps; the knob scales in 5 % steps")
    func handles() throws {
        let layout = try #require(scene.handleLayout(camera: camera, in: size))
        let (_, tip) = try #require(layout.segment(.moveX))
        let start = onScreen(tip)
        #expect(scene.hitTest(start, camera: camera, in: size).handle?.handle == .moveX)
        input.dragBegan(.touch, at: start, location: start)
        input.dragChanged(.touch, to: onScreen(tip + SIMD3(12.3, 0, 0)))
        input.dragEnded(.touch)
        #expect(close(scene[id]!.transform.translation.x, 129.5, 0.01) && close(scene[id]!.transform.translation.y, 117.5))

        scene.tool = .rotate
        let ring = try #require(scene.handleLayout(camera: camera, in: size))
        let right = ring.ringCenter + SIMD3(ring.ringRadius, 0, 0)
        input.dragBegan(.touch, at: onScreen(right), location: onScreen(right))
        let quarter = ring.ringCenter + SIMD3(cos(1.4), sin(1.4), 0) * ring.ringRadius
        input.dragChanged(.touch, to: onScreen(quarter))
        input.dragEnded(.touch)
        let degrees = scene[id]!.transform.rotation * 180 / .pi
        #expect(close(degrees / 15, (degrees / 15).rounded(), 1e-3) && degrees > 60 && degrees < 100)

        scene.tool = .scale
        let knobLayout = try #require(scene.handleLayout(camera: camera, in: size))
        let knob = onScreen(knobLayout.knob)
        let middle = onScreen(scene[id]!.bounds.center)
        input.dragBegan(.touch, at: knob, location: knob)
        input.dragChanged(.touch, to: CGPoint(x: middle.x + (knob.x - middle.x) * 2, y: middle.y + (knob.y - middle.y) * 2))
        input.dragEnded(.touch)
        #expect(close(scene[id]!.transform.scale.x, 2, 0.051) && close(scene[id]!.bounds.min.z, 0, 1e-3))
    }

    @Test("Taps select and deselect; the Pencil cycles tools; hovering highlights")
    func tapsAndTools() {
        input.tap(at: CGPoint(x: 5, y: 5))
        #expect(scene.selection == nil)
        input.tap(at: cubeCenter)
        #expect(scene.selection == id)
        input.pencilAction()
        #expect(scene.tool == .rotate)
        input.hover(at: cubeCenter, source: .pencil)
        #expect(scene.hovered == .object(id))
        input.hover(at: nil)
        #expect(scene.hovered == nil)
    }

    @Test("A read-only scene selects and fits, but drags orbit about the object")
    func readOnly() {
        scene.isEditable = false
        let before = scene[id]!.transform
        let start = camera
        input.dragBegan(.touch, at: cubeCenter, location: cubeCenter)
        input.dragChanged(.touch, to: CGPoint(x: cubeCenter.x + 60, y: cubeCenter.y))
        input.dragEnded(.touch)
        #expect(scene[id]!.transform == before)
        #expect(camera.yaw != start.yaw)
        #expect(scene.handleLayout(camera: camera, in: size) == nil)
        input.doubleTap(at: onScreen(scene[id]!.bounds.center))
        #expect(close(camera.target.x, 117.5) && camera.distance < Self.plateView.distance / 3)
    }
}

@Suite("Model scene snapshots")
@MainActor
struct ModelSceneSnapshotTests {
    @Test("A snapshot draws the objects where they're placed")
    func snapshot() {
        let scene = ModelScene()
        let id = scene.add(cube(), name: "Cube")
        let camera = ViewportCamera(target: .zero, yaw: 0, pitch: 0.3, distance: 150)
        func middle(_ image: ViewportImage) -> Double {
            var sum = 0, count = 0
            for y in 0..<image.height { for x in 0..<image.width where image[x, y].w > 0 { sum += x; count += 1 } }
            return count > 0 ? Double(sum) / Double(count) : -1
        }
        let centered = scene.snapshot(width: 40, height: 40, camera: camera)
        #expect(abs(middle(centered) - 19.5) < 1)
        scene.setTransform(ModelTransform(translation: SIMD3(25, 0, 0)), of: id)
        let moved = scene.snapshot(width: 40, height: 40, camera: camera)
        #expect(middle(moved) > 25, "moved to the right")
    }
}

@Suite("Model exports")
struct ModelExportTests {
    @Test("An export is taken on the main actor and drawn, written, and shared off it")
    func offTheMainActor() async throws {
        let export = await MainActor.run {
            let scene = ModelScene(stage: volume)
            scene.add(cube(), name: "Cube")
            return scene.export(named: "Cube")
        }
        let (image, png, usdz) = try await Task.detached {
            return (export.snapshot(width: 32, height: 32), try export.png(), try export.temporaryUSDZ())
        }.value
        defer { try? FileManager.default.removeItem(at: usdz.deletingLastPathComponent()) }
        #expect(image.pixels.contains { $0 != 0 }, "something was drawn")
        #expect(png.starts(with: [0x89, 0x50, 0x4E, 0x47]), "a PNG")
        #expect(usdz.lastPathComponent == "Cube.usdz")
        let bytes = try Data(contentsOf: usdz)
        #expect(bytes.starts(with: [0x50, 0x4B, 0x03, 0x04]), "a USDZ is a ZIP")
    }

    @Test("A scene's export is a copy: later edits don't change it")
    @MainActor
    func exportIsAValue() {
        let scene = ModelScene(stage: volume)
        let id = scene.add(cube(), name: "Cube")
        let export = scene.export(named: "Plate")
        scene.setTransform(ModelTransform(translation: SIMD3(25, 0, 0)), of: id)
        #expect(export.objects.first?.transform != scene.objects.first?.transform)
        #expect(export.name == "Plate")
    }
}
