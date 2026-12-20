// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif
@testable import Sampo3D

/// The scenarios behind `spec/vectors`, one per rule in docs/spec.md. Their expectations come
/// from running them (`VectorTests.writeVectors`); the analytic tests in CameraTests and
/// GestureTests check the properties those numbers must have.
enum VectorScenarios {
    typealias Event = Vector.Event
    typealias P = Vector.Point

    static let view = P(x: 800, y: 600)
    static let size = CGSize(width: 800, height: 600)
    /// Looking at an Ender-3-sized bed from the front, 30° up.
    static let start = ViewportCamera(target: SIMD3(117.5, 117.5, 62.5), yaw: 0, pitch: ViewportCamera.defaultPitch,
                                      distance: 700)
    static let selectedBox = Vector.Box(id: 1, min: SIMD3(107.5, 107.5, 0), max: SIMD3(127.5, 127.5, 20))
    static let otherBox = Vector.Box(id: 2, min: SIMD3(30, 150, 0), max: SIMD3(50, 170, 20))
    static let scene = Vector.Scene(bounds: ViewportBounds(min: .zero, max: SIMD3(235, 235, 250)),
                                    boxes: [selectedBox, otherBox], selected: 1)

    static func screen(_ point: SIMD3<Float>, _ camera: ViewportCamera = start) -> P {
        P(camera.project(point, in: size)!.point)
    }
    static let onSelected = screen(SIMD3(117.5, 117.5, 10))
    static let onOther = screen(SIMD3(40, 160, 10))
    static let handle = screen(SIMD3(133.5, 117.5, 10))
    static let empty = P(x: 40, y: 40)
    static func moved(_ p: P, _ dx: Double, _ dy: Double = 0) -> P { P(x: p.x + dx, y: p.y + dy) }

    static func drag(_ source: String, from: P, by dx: Double, _ dy: Double = 0, modifiers: [String]? = nil,
                     snapping: Bool? = nil, velocity: P? = nil, cancelled: Bool? = nil) -> [Event] {
        [Event(type: "dragBegan", source: source, start: from, location: moved(from, dx / 4, dy / 4), modifiers: modifiers),
         Event(type: "dragChanged", source: source, location: moved(from, dx, dy), snapping: snapping),
         Event(type: "dragEnded", source: source, velocity: velocity, cancelled: cancelled)]
    }

    static func key(_ key: String, _ modifiers: [String] = [], appHandles: Bool? = nil) -> Event {
        Event(type: "key", modifiers: modifiers, key: key, appHandles: appHandles)
    }

    static func vector(_ name: String, _ rule: String, scene: Vector.Scene = scene, camera: ViewportCamera? = start,
                       _ events: [Event]) -> Vector {
        Vector(name: name, rule: rule, view: view, scene: scene, camera: camera, events: events,
               expect: .init(atHome: false, camera: start, content: []))
    }

    static var all: [Vector] {
        var undoScene = scene
        undoScene.undoTaps = true
        var rollScene = scene
        rollScene.allowsRoll = true
        return [
            vector("01-orbit-empty-space", "One finger on empty space orbits about the view's center, 0.4° a point",
                   drag("touch", from: empty, by: 60, 25)),
            vector("02-orbit-around-object", "An orbit starting over an object turns about the surface point under the finger",
                   drag("touch", from: onOther, by: -80, 30)),
            vector("03-drag-selected-object", "One finger on the selected object drags it",
                   drag("touch", from: onSelected, by: 40)),
            vector("04-unselected-object-orbits", "One finger on an unselected object orbits",
                   drag("touch", from: onOther, by: 40)),
            vector("05-long-press-picks-up", "A long press picks up any object",
                   drag("longPress", from: onOther, by: 30)),
            vector("06-long-press-on-nothing", "A long press on empty space does nothing",
                   drag("longPress", from: empty, by: 30)),
            vector("07-handle-in-front", "A drag on a handle's drawn shape grabs the handle",
                   drag("touch", from: handle, by: 20)),
            vector("08-pencil-grabs-finely", "The Pencil grabs any object, finely",
                   drag("pencil", from: onOther, by: 15, snapping: false)),
            vector("09-pencil-while-finger-orbits", "The Pencil drags while a finger orbits",
                   [Event(type: "dragBegan", source: "touch", start: empty, location: empty),
                    Event(type: "dragBegan", source: "pencil", start: onOther, location: onOther),
                    Event(type: "dragChanged", source: "touch", location: moved(empty, 50)),
                    Event(type: "dragChanged", source: "pencil", location: moved(onOther, 10)),
                    Event(type: "dragEnded", source: "pencil"), Event(type: "dragEnded", source: "touch")]),
            vector("10-two-finger-pan-and-pinch", "Two fingers pan and pinch zoom toward their center",
                   [Event(type: "pinchBegan", location: P(x: 520, y: 260)),
                    Event(type: "pinchChanged", scale: 1.8, translation: P(x: 40, y: -20)),
                    Event(type: "pinchEnded")]),
            vector("11-two-fingers-take-over-orbit", "Two fingers take over from a one-finger orbit",
                   [Event(type: "dragBegan", source: "touch", start: empty, location: empty),
                    Event(type: "dragChanged", source: "touch", location: moved(empty, 20)),
                    Event(type: "pinchBegan", location: P(x: 400, y: 300)),
                    Event(type: "pinchChanged", scale: 0.5, translation: P(x: 0, y: 0)),
                    Event(type: "dragChanged", source: "touch", location: moved(empty, 200)),
                    Event(type: "pinchEnded"), Event(type: "dragEnded", source: "touch")]),
            vector("12-two-fingers-dont-interrupt-content", "Two fingers don't interrupt a finger dragging content",
                   [Event(type: "dragBegan", source: "touch", start: onSelected, location: onSelected),
                    Event(type: "pinchBegan", location: P(x: 400, y: 300)),
                    Event(type: "pinchChanged", scale: 3, translation: P(x: 50, y: 0)),
                    Event(type: "pinchEnded"), Event(type: "dragEnded", source: "touch")]),
            vector("13-twist-off", "Twisting does nothing unless roll is turned on",
                   [Event(type: "pinchBegan", location: P(x: 400, y: 300)),
                    Event(type: "pinchChanged", scale: 1, translation: P(x: 0, y: 0), rotation: 0.6),
                    Event(type: "pinchEnded")]),
            vector("14-twist-rolls", "Twisting rolls when turned on", scene: rollScene,
                   [Event(type: "pinchBegan", location: P(x: 400, y: 300)),
                    Event(type: "pinchChanged", scale: 1, translation: P(x: 0, y: 0), rotation: 0.6),
                    Event(type: "pinchEnded")]),
            vector("15-secondary-button-pans", "A secondary-button drag pans, keeping the point under the pointer",
                   drag("secondaryButton", from: onSelected, by: 50, -20)),
            vector("16-option-drag-orbits", "⌥ with the primary button orbits, even over the selection",
                   drag("primaryButton", from: onSelected, by: 50, modifiers: ["option"])),
            vector("17-wheel-zooms-toward-pointer", "A wheel notch zooms 1.15× toward the pointer",
                   [Event(type: "zoom", location: P(x: 150, y: 450), steps: 2)]),
            vector("18-trackpad-scroll-pans", "A trackpad scroll pans", [Event(type: "scroll", translation: P(x: 30, y: 45))]),
            vector("19-flick-coasts", "A flick coasts to a stop", drag("touch", from: empty, by: 20, velocity: P(x: 900, y: -300)) +
                   [Event(type: "coast")]),
            vector("20-double-tap-fits-object", "A double tap on an object fits it, keeping the angles",
                   [Event(type: "doubleTap", location: onOther)]),
            vector("21-double-tap-goes-home", "A double tap on empty space goes home", [Event(type: "doubleTap", location: empty)]),
            vector("22-taps", "A tap selects; undo and redo taps only when turned on",
                   [Event(type: "tap", location: onOther), Event(type: "multiFingerTap", touches: 2)]),
            vector("23-undo-redo-taps", "Two fingers undo and three redo when turned on", scene: undoScene,
                   [Event(type: "multiFingerTap", touches: 2), Event(type: "multiFingerTap", touches: 3)]),
            vector("24-arrow-keys", "Arrows orbit 15° unless the app uses them; ⌥ arrows always orbit; ⇧ arrows pan",
                   [key("rightArrow"), key("leftArrow", appHandles: true), key("upArrow", ["option"], appHandles: true),
                    key("downArrow", ["shift"])]),
            vector("25-command-keys", "⌘+ and ⌘− zoom 1.15×", [key("=", ["command"]), key("=", ["command"]), key("-", ["command"])]),
            vector("26-command-zero-goes-home", "⌘0 goes home", [key("rightArrow"), key("0", ["command"])]),
            vector("27-cancelled-drag", "A cancelled drag puts content back", drag("touch", from: onSelected, by: 40, cancelled: true)),
            vector("28-pitch-clamps", "Pitch stays within −85° and 89°", drag("touch", from: empty, by: 0, 5_000)),
        ]
    }
}
