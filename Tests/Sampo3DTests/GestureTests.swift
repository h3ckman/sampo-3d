// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif
import Testing
@testable import Sampo3D

/// A plate of boxes with one move handle beside the selected box, hit-tested by ray casting as
/// a real renderer would, recording what the viewport asks of it. The test vectors use it too.
@MainActor
final class FakePlate: ViewportManipulating, ViewportRenderer {
    enum Handle: String, Hashable, Sendable { case moveX }

    var boxes: [Int: ViewportBounds] = [:]
    var selection: Int?
    var log: [String] = []
    var drawn: [ViewportCamera] = []
    var bounds: ViewportBounds? = volume

    /// The handle sits just right of the selected box; 44-point touch target, 12-point shape.
    func handlePosition() -> SIMD3<Float>? {
        guard let selection, let box = boxes[selection] else { return nil }
        return SIMD3(box.max.x + 6, box.center.y, box.center.z)
    }

    func hitTest(_ point: CGPoint, camera: ViewportCamera, in size: CGSize) -> ViewportHit<Handle, Int> {
        var hit = ViewportHit<Handle, Int>()
        let ray = camera.ray(through: point, in: size)
        for (id, box) in boxes {
            guard let t = ray.intersection(with: box) else { continue }
            let depth = camera.depth(of: ray.point(at: t))
            if depth < hit.object?.depth ?? .infinity { hit.object = .init(id, isSelected: id == selection, depth: depth) }
        }
        if let position = handlePosition(), let projected = camera.project(position, in: size) {
            let distance = distanceBetween(projected.point, point)
            if distance <= 22 { hit.handle = .init(.moveX, isOnShape: distance <= 6, depth: projected.depth) }
        }
        return hit
    }

    func bounds(of object: Int) -> ViewportBounds? { boxes[object] }

    func beginDrag(_ target: ViewportDragTarget<Handle, Int>, at point: CGPoint, precision: ViewportDragPrecision) {
        log.append("begin \(Self.name(target)) \(precision)")
    }
    func continueDrag(to point: CGPoint, snapping: Bool) { log.append(snapping ? "move" : "move unsnapped") }
    func endDrag() { log.append("end") }
    func cancelDrag() { log.append("cancel") }
    func tap(at point: CGPoint) { log.append("tap") }
    func hover(_ target: ViewportDragTarget<Handle, Int>?) { log.append("hover \(target.map(Self.name) ?? "nothing")") }
    func undo() { log.append("undo") }
    func redo() { log.append("redo") }
    func pencilAction() { log.append("pencil action") }
    func draw(from camera: ViewportCamera) { drawn.append(camera) }

    static func name(_ target: ViewportDragTarget<Handle, Int>) -> String {
        switch target {
        case .handle(let handle): "handle \(handle.rawValue)"
        case .object(let id): "object \(id)"
        case .camera: "camera"
        }
    }
}

func distanceBetween(_ a: CGPoint, _ b: CGPoint) -> CGFloat {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).squareRoot()
}

@Suite("What a drag grabs")
struct DragTargetTests {
    typealias Hit = ViewportHit<String, Int>

    @Test("Empty space orbits")
    func nothing() {
        #expect(ViewportDragTarget(Hit.nothing, picksUp: false) == .camera)
        #expect(ViewportDragTarget(Hit.nothing, picksUp: true) == .camera)
    }

    @Test("A finger drags the selected object; others need a long press or the Pencil")
    func selection() {
        #expect(ViewportDragTarget(Hit(object: .init(1, isSelected: true, depth: 100)), picksUp: false) == .object(1))
        #expect(ViewportDragTarget(Hit(object: .init(2, isSelected: false, depth: 100)), picksUp: false) == .camera)
        #expect(ViewportDragTarget(Hit(object: .init(2, isSelected: false, depth: 100)), picksUp: true) == .object(2))
        #expect(ViewportDragTarget(Hit(object: .init(1, isSelected: true, depth: 100, isMovable: false)), picksUp: true) == .camera)
    }

    @Test("A handle behind the object doesn't steal the touch; one in front does")
    func handleDepth() {
        let behind = Hit(handle: .init("x", isOnShape: true, depth: 120), object: .init(1, isSelected: true, depth: 100))
        #expect(ViewportDragTarget(behind, picksUp: false) == .object(1))
        let inFront = Hit(handle: .init("x", isOnShape: true, depth: 90), object: .init(1, isSelected: true, depth: 100))
        #expect(ViewportDragTarget(inFront, picksUp: false) == .handle("x"))
    }

    @Test("The handle's larger touch target loses to the object, and wins over empty space or other objects")
    func handleReach() {
        let nearSelected = Hit(handle: .init("x", isOnShape: false, depth: 90), object: .init(1, isSelected: true, depth: 100))
        #expect(ViewportDragTarget(nearSelected, picksUp: false) == .object(1))
        #expect(ViewportDragTarget(Hit(handle: .init("x", isOnShape: false, depth: 90)), picksUp: false) == .handle("x"))
        let nearOther = Hit(handle: .init("x", isOnShape: false, depth: 90), object: .init(2, isSelected: false, depth: 100))
        #expect(ViewportDragTarget(nearOther, picksUp: false) == .handle("x"))
    }
}

@Suite("Gestures")
@MainActor
struct GestureTests {
    let plate = FakePlate()
    let input = ViewportInput()

    init() {
        plate.boxes = [1: ViewportBounds(min: SIMD3(107.5, 107.5, 0), max: SIMD3(127.5, 127.5, 20)),
                       2: ViewportBounds(min: SIMD3(30, 150, 0), max: SIMD3(50, 170, 20))]
        plate.selection = 1
        input.runsTimers = false
        input.viewSize = viewSize
        input.renderer = plate
        input.setContent(plate)
    }

    func onScreen(_ point: SIMD3<Float>) -> CGPoint { input.displayedCamera.project(point, in: viewSize)!.point }
    func moved(_ p: CGPoint, _ dx: CGFloat, _ dy: CGFloat = 0) -> CGPoint { CGPoint(x: p.x + dx, y: p.y + dy) }
    var selectedCenter: CGPoint { onScreen(SIMD3(117.5, 117.5, 10)) }
    var otherCenter: CGPoint { onScreen(SIMD3(40, 160, 10)) }
    let empty = CGPoint(x: 20, y: 20)

    @Test("A drag on empty space orbits about the view's center and isn't an edit")
    func orbitOnEmptySpace() {
        let start = input.displayedCamera
        #expect(input.dragBegan(.touch, at: empty, location: moved(empty, 10)))
        input.dragChanged(.touch, to: moved(empty, 60))
        input.dragEnded(.touch)
        #expect(close(input.displayedCamera.yaw, start.yaw - 50 * ViewportCamera.orbitRate))
        #expect(close(input.displayedCamera.target, start.target), "turned about the target")
        #expect(input.camera != nil)
        #expect(plate.log.isEmpty)
    }

    @Test("An orbit starting over an object turns about the point under the finger")
    func orbitAroundTheObject() {
        let start = input.displayedCamera
        let surface = start.point(under: otherCenter, atDepth: plate.hitTest(otherCenter, camera: start, in: viewSize).object!.depth,
                                  in: viewSize)
        let distance = length(start.position - surface)
        input.dragBegan(.touch, at: otherCenter, location: otherCenter)
        input.dragChanged(.touch, to: moved(otherCenter, 80, 30))
        input.dragEnded(.touch)
        #expect(plate.log.isEmpty, "an unselected object isn't grabbed")
        #expect(close(length(input.displayedCamera.position - surface), distance, 0.1))
        #expect(!close(input.displayedCamera.target, start.target))
    }

    @Test("A finger on the selected object drags it; ⇧ turns snapping off")
    func dragSelected() {
        let camera = input.displayedCamera
        input.dragBegan(.touch, at: selectedCenter, location: moved(selectedCenter, 10))
        input.dragChanged(.touch, to: moved(selectedCenter, 30), snapping: false)
        input.dragEnded(.touch)
        #expect(plate.log == ["begin object 1 standard", "move", "move unsnapped", "end"])
        #expect(input.displayedCamera == camera)
    }

    @Test("⌥ with the primary button orbits even over the selected object")
    func optionOrbits() {
        input.dragBegan(.primaryButton, at: selectedCenter, location: selectedCenter, modifiers: .option)
        input.dragChanged(.primaryButton, to: moved(selectedCenter, 40))
        input.dragEnded(.primaryButton)
        #expect(plate.log.isEmpty && input.camera != nil)
    }

    @Test("What a drag grabs comes from where the finger came down")
    func touchDownDecides() {
        let start = moved(selectedCenter, 0, -8)
        input.dragBegan(.touch, at: start, location: moved(start, 0, -200))
        #expect(plate.log.first == "begin object 1 standard")
        input.dragEnded(.touch)
        plate.log = []
        input.dragBegan(.touch, at: empty, location: selectedCenter)
        #expect(plate.log.isEmpty)
    }

    @Test("An unselected object needs a long press; a long press on nothing does nothing")
    func longPress() {
        input.dragBegan(.touch, at: otherCenter, location: otherCenter)
        input.dragEnded(.touch)
        #expect(plate.log.isEmpty)
        #expect(input.dragBegan(.longPress, at: otherCenter, location: otherCenter))
        input.dragEnded(.longPress, cancelled: true)
        #expect(plate.log == ["begin object 2 standard", "cancel"])
        let camera = input.displayedCamera
        #expect(!input.dragBegan(.longPress, at: empty, location: empty))
        input.dragChanged(.longPress, to: moved(empty, 100))
        #expect(input.displayedCamera == camera)
    }

    @Test("A handle in front of the object grabs; the object wins over a handle target behind it")
    func handles() {
        let handle = onScreen(plate.handlePosition()!)
        input.dragBegan(.touch, at: handle, location: handle)
        input.dragEnded(.touch)
        #expect(plate.log.first == "begin handle moveX standard")
        plate.log = []
        let edge = onScreen(SIMD3(126.5, 117.5, 10))
        #expect(distanceBetween(edge, handle) < 22)
        input.dragBegan(.touch, at: edge, location: edge)
        input.dragEnded(.touch)
        #expect(plate.log.first == "begin object 1 standard")
    }

    @Test("The Pencil grabs any object finely while a finger orbits, and hovering shows what it would grab")
    func pencilAndFinger() {
        let yaw = input.displayedCamera.yaw
        input.hover(at: otherCenter, source: .pencil)
        input.hover(at: otherCenter, source: .primaryButton)
        input.hover(at: nil)
        input.dragBegan(.touch, at: empty, location: empty)
        #expect(input.dragBegan(.pencil, at: otherCenter, location: otherCenter))
        input.dragChanged(.touch, to: moved(empty, 40))
        input.dragChanged(.pencil, to: moved(otherCenter, 5))
        input.dragEnded(.pencil)
        input.dragEnded(.touch)
        #expect(plate.log == ["hover object 2", "hover nothing", "hover nothing", "begin object 2 fine", "move", "end"])
        #expect(input.displayedCamera.yaw != yaw)
    }

    @Test("Two fingers pan and zoom toward the fingers, and take over from a one-finger orbit")
    func twoFingers() {
        input.dragBegan(.touch, at: empty, location: empty)
        input.dragChanged(.touch, to: moved(empty, 20))
        let afterOrbit = input.displayedCamera
        let centroid = CGPoint(x: 500, y: 250)
        #expect(input.pinchBegan(at: centroid))
        let anchor = afterOrbit.point(under: centroid, atDepth: afterOrbit.distance, in: viewSize)
        input.pinchChanged(scale: 2, translation: CGSize(width: 30, height: -10))
        input.dragChanged(.touch, to: moved(empty, 200))
        #expect(close(input.displayedCamera.yaw, afterOrbit.yaw), "the orbit stopped")
        #expect(close(input.displayedCamera.distance, afterOrbit.distance / 2, 0.01))
        #expect(close(input.displayedCamera.project(anchor, in: viewSize)!.point, CGPoint(x: 530, y: 240)),
                "the point under the fingers follows them")
        input.pinchEnded()
        input.dragEnded(.touch)
    }

    @Test("Twisting rolls only when turned on")
    func twist() {
        input.pinchBegan(at: CGPoint(x: 400, y: 300))
        input.pinchChanged(scale: 1, translation: .zero, rotation: 0.5)
        #expect(input.displayedCamera.roll == 0)
        input.pinchEnded()
        input.allowsRoll = true
        input.pinchBegan(at: CGPoint(x: 400, y: 300))
        input.pinchChanged(scale: 1, translation: .zero, rotation: 0.5)
        #expect(close(input.displayedCamera.roll, 0.5))
        input.pinchEnded()
    }

    @Test("Two fingers never interrupt a finger dragging content, but move the camera under the Pencil")
    func twoFingersAndContent() {
        input.dragBegan(.touch, at: selectedCenter, location: selectedCenter)
        let camera = input.displayedCamera
        #expect(!input.pinchBegan(at: CGPoint(x: 400, y: 300)))
        input.pinchChanged(scale: 3, translation: .zero)
        #expect(input.displayedCamera == camera)
        input.pinchEnded()
        input.dragEnded(.touch)

        input.dragBegan(.pencil, at: selectedCenter, location: selectedCenter)
        #expect(input.pinchBegan(at: CGPoint(x: 400, y: 300)))
        input.pinchChanged(scale: 1.5, translation: .zero)
        #expect(input.displayedCamera.distance < camera.distance)
        input.pinchEnded()
        input.dragEnded(.pencil)
    }

    @Test("Secondary-button drags pan; the wheel zooms 1.15× a notch toward the pointer; trackpad scrolls pan")
    func pointer() {
        let start = input.displayedCamera
        input.dragBegan(.secondaryButton, at: selectedCenter, location: selectedCenter)
        input.dragChanged(.secondaryButton, to: moved(selectedCenter, 50))
        input.dragEnded(.secondaryButton)
        #expect(plate.log.isEmpty, "panning never grabs")
        #expect(input.displayedCamera.target != start.target && input.displayedCamera.yaw == start.yaw)
        let pointer = CGPoint(x: 150, y: 450)
        let before = input.displayedCamera
        let anchor = before.point(under: pointer, atDepth: before.distance, in: viewSize)
        input.zoom(steps: 1, toward: pointer)
        #expect(close(input.displayedCamera.distance, before.distance / 1.15, 0.01))
        #expect(close(input.displayedCamera.project(anchor, in: viewSize)!.point, pointer))
        let target = input.displayedCamera.target
        input.scroll(by: CGSize(width: 0, height: 20))
        #expect(input.displayedCamera.target != target)
    }

    @Test("Flicks coast to a stop; Reduce Motion stops at once")
    func coasting() {
        input.dragBegan(.touch, at: empty, location: empty)
        input.dragChanged(.touch, to: moved(empty, 10))
        input.dragEnded(.touch, velocity: CGSize(width: 800, height: 0))
        #expect(input.isCoasting)
        let yaw = input.displayedCamera.yaw
        while input.stepInertia(seconds: 1.0 / 60) {}
        #expect(!input.isCoasting)
        #expect(input.displayedCamera.yaw < yaw - 0.5, "kept turning after the finger lifted")
        input.reduceMotion = true
        input.dragBegan(.touch, at: empty, location: empty)
        input.dragEnded(.touch, velocity: CGSize(width: 800, height: 0))
        #expect(!input.isCoasting)
    }

    @Test("Taps: one selects; undo and redo taps only when turned on; a double tap fits the object or goes home")
    func taps() {
        input.tap(at: selectedCenter)
        input.multiFingerTap(touches: 2)
        input.undoTapsEnabled = true
        input.multiFingerTap(touches: 2)
        input.multiFingerTap(touches: 3)
        input.pencilAction()
        #expect(plate.log == ["tap", "undo", "redo", "pencil action"])

        input.doubleTap(at: otherCenter)
        let fitted = input.displayedCamera
        #expect(close(fitted.target, plate.boxes[2]!.center) && fitted.distance < input.home.distance / 3)
        input.doubleTap(at: empty)
        #expect(input.camera == nil && input.displayedCamera == input.home)
    }

    @Test("Keys: arrows orbit unless the app uses them; ⌥ arrows always orbit; ⇧ arrows pan; ⌘± zoom; ⌘0 goes home")
    func keys() {
        let home = input.displayedCamera
        #expect(input.keyPressed(.init(.rightArrow)))
        #expect(close(input.displayedCamera.yaw, home.yaw - ViewportCamera.orbitStep))
        let nudges: @MainActor (ViewportInput.KeyPress) -> Bool = { $0.key == .leftArrow }
        let before = input.displayedCamera
        #expect(input.keyPressed(.init(.leftArrow), app: nudges))
        #expect(input.displayedCamera == before, "the app nudged instead")
        #expect(input.keyPressed(.init(.leftArrow, modifiers: .option), app: nudges))
        #expect(close(input.displayedCamera.yaw, home.yaw))
        #expect(input.keyPressed(.init(.upArrow, modifiers: .option)))
        #expect(close(input.displayedCamera.pitch, home.pitch - ViewportCamera.orbitStep))
        let target = input.displayedCamera.target
        #expect(input.keyPressed(.init(.leftArrow, modifiers: .shift)))
        #expect(close(length(input.displayedCamera.target - target), input.displayedCamera.distance * 0.05, 0.01))
        #expect(input.keyPressed(.init(.character("="), modifiers: .command)))
        #expect(input.keyPressed(.init(.character("-"), modifiers: .command)))
        #expect(input.keyPressed(.init(.character("0"), modifiers: .command)))
        #expect(input.camera == nil)
        #expect(!input.keyPressed(.init(.character("1"), modifiers: .command)))
        #expect(!input.keyPressed(.init(.home)))
    }

    @Test("At home, the camera refits to the view, the covered edges, and the bounds until it's moved")
    func refits() {
        var reported: [ViewportCamera?] = []
        input.onChange = { reported.append($0) }
        let wide = input.displayedCamera
        input.viewSize = CGSize(width: 400, height: 900)
        #expect(input.displayedCamera != wide && input.camera == nil)
        #expect(plate.drawn.last == input.displayedCamera)
        input.obscured = ViewportInsets(bottom: 300)
        let sheet = input.displayedCamera
        plate.bounds = ViewportBounds(min: .zero, max: SIMD3(20, 20, 20))
        input.refresh()
        #expect(input.displayedCamera.distance < sheet.distance)
        #expect(reported.isEmpty, "refits aren't the user's changes")
        input.keyPressed(.init(.rightArrow, modifiers: .option))
        let moved = input.displayedCamera
        input.viewSize = viewSize
        #expect(input.displayedCamera == moved)
        #expect(reported == [moved])
    }

    @Test("Resets and standard views animate over 0.3 s, unless Reduce Motion is on")
    func animation() async throws {
        input.runsTimers = true
        input.keyPressed(.init(.rightArrow, modifiers: .option))
        var reported: [ViewportCamera?] = []
        input.onChange = { reported.append($0) }
        input.face(.top)
        #expect(input.isAnimating)
        input.setCamera(ViewportCamera(target: .zero, distance: 5))
        #expect(input.displayedCamera.distance != 5, "the binding can't interrupt an animation")
        try await Task.sleep(for: .milliseconds(600))
        #expect(!input.isAnimating)
        #expect(close(input.displayedCamera.pitch, ViewportCamera.pitchRange.upperBound))
        #expect(reported == [input.home.facing(.top)])
        input.reduceMotion = true
        input.reset()
        #expect(!input.isAnimating && input.camera == nil)
    }

    @Test("The app sets the camera without hearing back")
    func setCamera() {
        var reported = 0
        input.onChange = { _ in reported += 1 }
        let camera = ViewportCamera(target: SIMD3(1, 2, 3), distance: 300)
        input.setCamera(camera)
        #expect(input.displayedCamera == camera && plate.drawn.last == camera)
        input.setCamera(nil)
        #expect(input.displayedCamera == input.home)
        #expect(reported == 0)
    }
}
