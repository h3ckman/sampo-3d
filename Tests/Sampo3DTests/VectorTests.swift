// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif
import Testing
@testable import Sampo3D

/// One test vector (docs/spec.md, "Test vectors"): a scene, a starting camera, a sequence of
/// input events, and the camera and content calls they must produce.
struct Vector: Codable {
    struct Scene: Codable {
        var bounds: ViewportBounds
        var boxes: [Box]
        var selected: Int?
        var undoTaps: Bool?
        var allowsRoll: Bool?
    }
    struct Box: Codable { var id: Int; var min: SIMD3<Float>; var max: SIMD3<Float> }
    struct Point: Codable { var x: Double; var y: Double }
    struct Event: Codable {
        var type: String            // dragBegan, dragChanged, dragEnded, pinchBegan, pinchChanged, pinchEnded,
                                    // scroll, zoom, tap, doubleTap, multiFingerTap, key, coast
        var source: String?         // touch, pencil, primaryButton, secondaryButton, longPress
        var start: Point?
        var location: Point?
        var modifiers: [String]?    // shift, control, option, command
        var snapping: Bool?
        var velocity: Point?
        var cancelled: Bool?
        var scale: Double?
        var translation: Point?
        var rotation: Double?
        var steps: Double?
        var touches: Int?
        var key: String?            // upArrow, downArrow, leftArrow, rightArrow, home, end, or a character
        var appHandles: Bool?       // the app uses this key (to nudge, say)
    }
    struct Expectation: Codable {
        var atHome: Bool
        var camera: ViewportCamera
        var content: [String]
    }

    var name: String
    var rule: String
    var view: Point
    var scene: Scene
    var camera: ViewportCamera?
    var events: [Event]
    var expect: Expectation
}

extension Vector.Point {
    init(_ point: CGPoint) { self.init(x: Double(point.x), y: Double(point.y)) }
    var point: CGPoint { CGPoint(x: x, y: y) }
    var size: CGSize { CGSize(width: x, height: y) }
}

@MainActor
enum VectorRunner {
    /// Replays a vector's events and returns what they produced.
    static func run(_ vector: Vector) -> Vector.Expectation {
        let plate = FakePlate()
        plate.bounds = vector.scene.bounds
        for box in vector.scene.boxes { plate.boxes[box.id] = ViewportBounds(min: box.min, max: box.max) }
        plate.selection = vector.scene.selected
        let input = ViewportInput()
        input.runsTimers = false
        input.viewSize = vector.view.size
        input.renderer = plate
        input.setContent(plate)
        input.undoTapsEnabled = vector.scene.undoTaps ?? false
        input.allowsRoll = vector.scene.allowsRoll ?? false
        if let camera = vector.camera { input.setCamera(camera) }
        plate.log = []
        for event in vector.events { apply(event, to: input) }
        return Vector.Expectation(atHome: input.camera == nil, camera: input.displayedCamera, content: plate.log)
    }

    static func apply(_ event: Vector.Event, to input: ViewportInput) {
        let source: ViewportInput.DragSource = switch event.source {
        case "pencil": .pencil
        case "primaryButton": .primaryButton
        case "secondaryButton": .secondaryButton
        case "longPress": .longPress
        default: .touch
        }
        var modifiers: ViewportInput.KeyPress.Modifiers = []
        for name in event.modifiers ?? [] {
            switch name {
            case "shift": modifiers.insert(.shift)
            case "control": modifiers.insert(.control)
            case "option": modifiers.insert(.option)
            case "command": modifiers.insert(.command)
            default: break
            }
        }
        let location = event.location?.point ?? .zero
        switch event.type {
        case "dragBegan": input.dragBegan(source, at: event.start?.point ?? location, location: location, modifiers: modifiers)
        case "dragChanged": input.dragChanged(source, to: location, snapping: event.snapping ?? true)
        case "dragEnded": input.dragEnded(source, velocity: event.velocity?.size ?? .zero, cancelled: event.cancelled ?? false)
        case "pinchBegan": input.pinchBegan(at: location)
        case "pinchChanged":
            input.pinchChanged(scale: event.scale ?? 1, translation: event.translation?.size ?? .zero,
                               rotation: event.rotation ?? 0)
        case "pinchEnded": input.pinchEnded()
        case "scroll": input.scroll(by: event.translation?.size ?? .zero)
        case "zoom": input.zoom(steps: Float(event.steps ?? 0), toward: event.location?.point)
        case "tap": input.tap(at: location)
        case "doubleTap": input.doubleTap(at: location)
        case "multiFingerTap": input.multiFingerTap(touches: event.touches ?? 2)
        case "key":
            let key: ViewportInput.KeyPress.Key = switch event.key ?? "" {
            case "upArrow": .upArrow
            case "downArrow": .downArrow
            case "leftArrow": .leftArrow
            case "rightArrow": .rightArrow
            case "home": .home
            case "end": .end
            case let character: .character(character)
            }
            let handles = event.appHandles ?? false
            input.keyPressed(.init(key, modifiers: modifiers), app: { _ in handles })
        case "coast":
            while input.stepInertia(seconds: 1.0 / 120) {}
        default:
            Issue.record("Unknown event type \(event.type)")
        }
    }
}

/// `spec/vectors` at the repository root, shared with other implementations.
let vectorsFolder = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .appendingPathComponent("spec/vectors")

func loadVectors() throws -> [Vector] {
    let files = try FileManager.default.contentsOfDirectory(at: vectorsFolder, includingPropertiesForKeys: nil)
        .filter { $0.pathExtension == "json" }
        .sorted { $0.lastPathComponent < $1.lastPathComponent }
    return try files.map { try JSONDecoder().decode(Vector.self, from: Data(contentsOf: $0)) }
}

@Suite("Test vectors")
@MainActor
struct VectorTests {
    @Test("Every vector in spec/vectors produces its camera and content calls")
    func vectors() throws {
        let vectors = try loadVectors()
        #expect(vectors.count >= 20)
        for vector in vectors {
            let result = VectorRunner.run(vector)
            let expected = vector.expect
            #expect(result.atHome == expected.atHome, "\(vector.name)")
            #expect(result.content == expected.content, "\(vector.name)")
            let a = result.camera, b = expected.camera
            #expect(length(a.target - b.target) < 1e-2 * max(1, b.distance / 100), "\(vector.name): target")
            #expect(abs(a.distance - b.distance) < 1e-3 * max(1, b.distance), "\(vector.name): distance")
            for (x, y, what) in [(a.yaw, b.yaw, "yaw"), (a.pitch, b.pitch, "pitch"), (a.roll, b.roll, "roll")] {
                #expect(abs((x - y).remainder(dividingBy: 2 * .pi)) < 1e-4, "\(vector.name): \(what)")
            }
        }
    }

    /// Rewrites the vectors' expectations from this implementation:
    /// `SAMPO3D_WRITE_VECTORS=1 swift test --filter VectorTests`. Review the diff before committing.
    @Test(.enabled(if: ProcessInfo.processInfo.environment["SAMPO3D_WRITE_VECTORS"] == "1"))
    func writeVectors() throws {
        try FileManager.default.createDirectory(at: vectorsFolder, withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        for var vector in VectorScenarios.all {
            vector.expect = VectorRunner.run(vector)
            try encoder.encode(vector).write(to: vectorsFolder.appendingPathComponent("\(vector.name).json"))
        }
    }
}
