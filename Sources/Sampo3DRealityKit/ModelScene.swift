// SPDX-License-Identifier: MPL-2.0
import Foundation
import Observation
import simd
import Sampo3D
import Sampo3DFormats

/// A mesh placed in a ``ModelScene``.
public struct ModelObject: Identifiable, Sendable {
    public let id: UUID
    public var name: String
    /// The mesh, centered on its own XY origin and resting on z = 0.
    public var mesh: ViewportMesh
    public var transform: ModelTransform
    /// The mesh's box in its own coordinates.
    public let localBounds: ViewportBounds

    /// The object's box in the world, as placed.
    public var bounds: ViewportBounds {
        let corners = (0..<8).map { i in
            SIMD3(i & 1 == 0 ? localBounds.min.x : localBounds.max.x, i & 2 == 0 ? localBounds.min.y : localBounds.max.y,
                  i & 4 == 0 ? localBounds.min.z : localBounds.max.z)
        }
        return ViewportBounds(corners.map(transform.apply))!
    }
}

/// Where an object is: a turn about Z, a scale, then a translation, in millimeters.
public struct ModelTransform: Hashable, Codable, Sendable {
    public var translation: SIMD3<Float>
    /// Radians about +Z.
    public var rotation: Float
    public var scale: SIMD3<Float>

    public init(translation: SIMD3<Float> = .zero, rotation: Float = 0, scale: SIMD3<Float> = SIMD3(repeating: 1)) {
        self.translation = translation
        self.rotation = rotation
        self.scale = scale
    }

    public func apply(_ p: SIMD3<Float>) -> SIMD3<Float> {
        let s = p * scale
        return SIMD3(s.x * cos(rotation) - s.y * sin(rotation), s.x * sin(rotation) + s.y * cos(rotation), s.z) + translation
    }

    /// Local to world, column-major.
    public var matrix: simd_float4x4 {
        let rotation = simd_float4x4(simd_quatf(angle: self.rotation, axis: SIMD3(0, 0, 1)))
        var m = rotation * simd_float4x4(diagonal: SIMD4(scale, 1))
        m.columns.3 = SIMD4(translation, 1)
        return m
    }
}

/// How far drags snap: the Pencil uses the fine steps, ⇧ turns snapping off.
public struct ModelSnapping: Hashable, Sendable {
    public var isEnabled = true
    /// Millimeters.
    public var move: Float
    /// Radians.
    public var rotate: Float
    /// A fraction of the size.
    public var scale: Float

    public init(isEnabled: Bool = true, move: Float = 1, rotate: Float = 15 * .pi / 180, scale: Float = 0.05) {
        self.isEnabled = isEnabled
        self.move = move
        self.rotate = rotate
        self.scale = scale
    }

    public static let standard = ModelSnapping()
    public static let fine = ModelSnapping(move: 0.1, rotate: 1 * .pi / 180, scale: 0.01)

    func snap(_ value: Float, _ step: Float) -> Float { isEnabled && step > 0 ? (value / step).rounded() * step : value }
}

/// The handles drawn on the selected object.
public enum ModelHandle: String, Hashable, Sendable, CaseIterable {
    case moveX, moveY, rotateZ, scaleUniform
}

/// The tool the handles belong to; Apple Pencil's double tap or squeeze cycles them.
public enum ModelTool: String, Hashable, Sendable, CaseIterable {
    case move, rotate, scale

    package var handles: [ModelHandle] {
        switch self {
        case .move: [.moveX, .moveY]
        case .rotate: [.rotateZ]
        case .scale: [.scaleUniform]
        }
    }
}

/// Meshes on a plate: what a ``ModelSceneView`` draws with RealityKit, and the content a
/// ``Sampo3D/ViewportView`` grabs, selects, and undoes.
///
/// Objects move across the plate, turn about Z, and scale, by handles sized in points (84-point
/// arms, 44-point touch targets) or by dragging the selected object itself, with snapping. Undo
/// and redo cover every change. Picking is our own ray cast, so it gives the same answer in
/// tests and in every renderer.
/// How long an object added to a ``ModelScene`` took to reach the screen, stage by stage,
/// for load-time budgets and benchmarks. Reading the file comes before and is the caller's.
public struct ModelLoadTimings: Hashable, Sendable {
    /// Placing the mesh on the plate: ``ModelScene/add(_:name:)``.
    public var add: Duration
    /// Turning it into RealityKit meshes, on the main actor.
    public var meshes: Duration?
    /// From the start of `add` to the first frame RealityKit updated with it.
    public var firstFrame: Duration?

    public init(add: Duration, meshes: Duration? = nil, firstFrame: Duration? = nil) {
        self.add = add
        self.meshes = meshes
        self.firstFrame = firstFrame
    }
}

@MainActor
@Observable
public final class ModelScene {
    public private(set) var objects: [ModelObject] = []
    public var selection: ModelObject.ID? { didSet { if selection != oldValue { changed() } } }
    public var tool: ModelTool = .move { didSet { if tool != oldValue { changed() } } }
    public var snapping = ModelSnapping.standard
    /// Whether drags may move objects. A viewer turns it off: taps still select, and drags
    /// orbit about the object under the finger.
    public var isEditable = true
    /// A build volume to show and frame (a printer's), or nil to frame the objects.
    public var stage: ViewportBounds? { didSet { changed() } }
    /// The object or handle a hovering Pencil or pointer would grab.
    public private(set) var hovered: ViewportDragTarget<ModelHandle, ModelObject.ID>? { didSet { if hovered != oldValue { changed() } } }
    /// The handle being dragged.
    public private(set) var activeHandle: ModelHandle?
    /// Bumped by every change the drawing depends on, except the camera.
    public private(set) var revision = 0
    /// How long the object added last took to reach the screen, stage by stage; filled in as a
    /// ``ModelSceneView`` draws it.
    public internal(set) var loadTimings: ModelLoadTimings?
    /// The objects' bounds when one was last added or removed.
    private var framedObjects: ViewportBounds?
    /// The object added last and when, until it's drawn.
    @ObservationIgnored var pendingDraw: (id: ModelObject.ID, added: ContinuousClock.Instant)?

    /// The camera last drawn from and the view's size (for handles sized in points).
    @ObservationIgnored public private(set) var camera = ViewportCamera(target: .zero, distance: 100)
    @ObservationIgnored package var viewSize = CGSize(width: 1, height: 1)
    @ObservationIgnored package var onDraw: (@MainActor (ViewportCamera) -> Void)?
    /// Answers picking instead of the ray cast over every triangle (a renderer that picks on the GPU).
    @ObservationIgnored package var objectPicker: (@MainActor (CGPoint, ViewportCamera, CGSize) -> (id: ModelObject.ID, point: SIMD3<Float>)?)?

    @ObservationIgnored private var drag: Drag?
    @ObservationIgnored private var undoStack: [Change] = []
    @ObservationIgnored private var redoStack: [Change] = []

    private struct Change { var id: ModelObject.ID; var before: ModelTransform; var after: ModelTransform }

    private struct Drag {
        var id: ModelObject.ID
        var handle: ModelHandle?
        var before: ModelTransform
        var grab: SIMD3<Float>
        var startPoint: CGPoint
        var precision: ViewportDragPrecision
    }

    public init(stage: ViewportBounds? = nil) {
        self.stage = stage
    }

    // MARK: Objects

    /// Adds a mesh, centered on the plate (or the origin) and resting on it, and selects it.
    @discardableResult
    public func add(_ mesh: ViewportMesh, name: String) -> ModelObject.ID {
        insert(Self.placing(mesh), name: name, started: .now)
    }

    /// Adds a mesh like ``add(_:name:)``, moving its points off the main actor first: for big
    /// meshes, whose points take a while to move.
    @discardableResult
    public func add(_ mesh: ViewportMesh, name: String) async -> ModelObject.ID {
        let start = ContinuousClock.now
        let placed = await Task.detached(priority: .userInitiated) { Self.placing(mesh) }.value
        return insert(placed, name: name, started: start)
    }

    /// The mesh moved so the center of its base is at the origin, and its bounds there.
    private nonisolated static func placing(_ mesh: ViewportMesh) -> (mesh: ViewportMesh, bounds: ViewportBounds) {
        var mesh = mesh
        let box = mesh.bounds ?? (SIMD3<Float>.zero, SIMD3<Float>.zero)
        let shift = SIMD3((box.min.x + box.max.x) / 2, (box.min.y + box.max.y) / 2, box.min.z)
        for i in mesh.parts.indices { mesh.parts[i].positions = mesh.parts[i].positions.map { $0 - shift } }
        return (mesh, ViewportBounds(min: box.min - shift, max: box.max - shift))
    }

    private func insert(_ placed: (mesh: ViewportMesh, bounds: ViewportBounds), name: String,
                        started start: ContinuousClock.Instant) -> ModelObject.ID {
        let center = stage.map { SIMD3($0.center.x, $0.center.y, 0) } ?? .zero
        let object = ModelObject(id: UUID(), name: name, mesh: placed.mesh, transform: ModelTransform(translation: center),
                                 localBounds: placed.bounds)
        objects.append(object)
        frameObjects()
        loadTimings = ModelLoadTimings(add: .now - start)
        pendingDraw = (object.id, start)
        selection = object.id
        changed()
        return object.id
    }

    public func remove(_ id: ModelObject.ID) {
        objects.removeAll { $0.id == id }
        frameObjects()
        if selection == id { selection = nil }
        undoStack.removeAll { $0.id == id }
        redoStack.removeAll { $0.id == id }
        changed()
    }

    /// Frames the objects with room around them on the plate: a quarter of their widest side
    /// on each side, so their handles and the plate around them show too.
    private func frameObjects() {
        guard let box = objects.map(\.bounds).reduce(nil, { $0?.union($1) ?? $1 }) else {
            framedObjects = nil
            return
        }
        let room = max(box.size.x, box.size.y) / 4
        framedObjects = ViewportBounds(min: box.min - SIMD3(room, room, 0), max: box.max + SIMD3(room, room, 0))
    }

    public subscript(id: ModelObject.ID) -> ModelObject? { objects.first { $0.id == id } }

    /// Moves an object, recording the change for undo.
    public func setTransform(_ transform: ModelTransform, of id: ModelObject.ID) {
        guard let before = self[id]?.transform, before != transform else { return }
        apply(transform, to: id)
        undoStack.append(Change(id: id, before: before, after: transform))
        redoStack.removeAll()
    }

    public var canUndo: Bool { !undoStack.isEmpty }
    public var canRedo: Bool { !redoStack.isEmpty }

    private func apply(_ transform: ModelTransform, to id: ModelObject.ID) {
        guard let index = objects.firstIndex(where: { $0.id == id }) else { return }
        objects[index].transform = transform
        changed()
    }

    private func changed() { revision &+= 1 }

    // MARK: Picking

    /// The object under a screen point and the surface point hit, nearest first.
    public func object(at point: CGPoint, camera: ViewportCamera, in size: CGSize) -> (id: ModelObject.ID, point: SIMD3<Float>)? {
        if let objectPicker { return objectPicker(point, camera, size) }
        let ray = camera.ray(through: point, in: size)
        var best: (ModelObject.ID, SIMD3<Float>, Float)?
        for object in objects {
            guard let t = hit(ray, object), t < best?.2 ?? .infinity else { continue }
            best = (object.id, ray.point(at: t), t)
        }
        return best.map { ($0.0, $0.1) }
    }

    /// How far along `ray` it meets `object`'s surface (Möller–Trumbore, both sides).
    func hit(_ ray: ViewportRay, _ object: ModelObject) -> Float? {
        let box = object.bounds
        guard ray.intersection(with: ViewportBounds(min: box.min - 0.01, max: box.max + 0.01)) != nil else { return nil }
        let inverse = object.transform.matrix.inverse
        let origin4 = inverse * SIMD4(ray.origin, 1), direction4 = inverse * SIMD4(ray.direction, 0)
        let o = SIMD3(origin4.x, origin4.y, origin4.z), d = SIMD3(direction4.x, direction4.y, direction4.z)
        var best = Float.infinity
        for part in object.mesh.parts {
            let p = part.positions
            for t in stride(from: 0, to: part.indices.count - 2, by: 3) {
                let a = p[Int(part.indices[t])], b = p[Int(part.indices[t + 1])], c = p[Int(part.indices[t + 2])]
                let e1 = b - a, e2 = c - a
                let h = simd_cross(d, e2)
                let det = simd_dot(e1, h)
                if abs(det) < 1e-12 { continue }
                let f = 1 / det
                let s = o - a
                let u = f * simd_dot(s, h)
                if u < 0 || u > 1 { continue }
                let q = simd_cross(s, e1)
                let v = f * simd_dot(d, q)
                if v < 0 || u + v > 1 { continue }
                let distance = f * simd_dot(e2, q)
                if distance > 1e-6, distance < best { best = distance }
            }
        }
        guard best.isFinite else { return nil }
        // The parameter was in the object's space; measure it in the world.
        let local = o + d * best
        let world = object.transform.matrix * SIMD4(local, 1)
        return simd_distance(SIMD3(world.x, world.y, world.z), ray.origin)
    }

    // MARK: Handles

    /// Handle geometry for the selected object, in the world, sized for `camera` and `size`.
    package struct HandleLayout {
        package var center: SIMD3<Float>
        /// Millimeters per 84-point arm at the object's depth.
        package var arm: Float
        package var half: SIMD3<Float>

        static let armPoints: Float = 84
        static let touchRadius: CGFloat = 22
        static let shapeRadius: CGFloat = 8

        package func segment(_ handle: ModelHandle) -> (SIMD3<Float>, SIMD3<Float>)? {
            switch handle {
            case .moveX:
                let start = half.x + arm * 0.15
                return (center + SIMD3(start, 0, 0), center + SIMD3(start + arm, 0, 0))
            case .moveY:
                let start = half.y + arm * 0.15
                return (center + SIMD3(0, start, 0), center + SIMD3(0, start + arm, 0))
            default:
                return nil
            }
        }

        package var ringRadius: Float { max(simd_length(SIMD2(half.x, half.y)), 1) + arm * 0.25 }
        package var ringCenter: SIMD3<Float> { SIMD3(center.x, center.y, center.z - half.z) }
        package var knob: SIMD3<Float> { center + SIMD3(half.x, -half.y, half.z) + SIMD3(1, -1, 1) * (arm * 0.2) }

        func ringPoints(_ count: Int = 64) -> [SIMD3<Float>] {
            (0..<count).map { k in
                let a = Float(k) / Float(count) * 2 * .pi
                return ringCenter + SIMD3(cos(a), sin(a), 0) * ringRadius
            }
        }
    }

    package func handleLayout(camera: ViewportCamera, in size: CGSize) -> HandleLayout? {
        guard isEditable, let id = selection, let object = self[id] else { return nil }
        let box = object.bounds
        let depth = max(camera.depth(of: box.center), 1)
        return HandleLayout(center: box.center, arm: camera.worldPerPoint(atDepth: depth, viewHeight: size.height) * HandleLayout.armPoints,
                            half: box.size / 2)
    }

    /// The nearest handle within its touch target: how far the point is from its drawn shape
    /// (points), and the depth of the nearest part of it.
    func handle(at point: CGPoint, camera: ViewportCamera, in size: CGSize) -> (ModelHandle, CGFloat, Float)? {
        guard let layout = handleLayout(camera: camera, in: size) else { return nil }
        var best: (ModelHandle, CGFloat, Float)?
        func consider(_ handle: ModelHandle, _ world: [SIMD3<Float>], closed: Bool) {
            let projected = world.compactMap { camera.project($0, in: size) }
            guard projected.count == world.count else { return }
            var nearest: (CGFloat, Float) = (.infinity, 0)
            if projected.count == 1 {
                nearest = (distance(point, projected[0].point), projected[0].depth)
            }
            let segments = projected.count - (closed ? 0 : 1)
            if projected.count > 1 {
                for i in 0..<segments {
                    let a = projected[i], b = projected[(i + 1) % projected.count]
                    let (d, t) = distanceToSegment(point, a.point, b.point)
                    if d < nearest.0 { nearest = (d, a.depth + (b.depth - a.depth) * Float(t)) }
                }
            }
            if nearest.0 <= HandleLayout.touchRadius, nearest.0 < best?.1 ?? .infinity { best = (handle, nearest.0, nearest.1) }
        }
        for handle in tool.handles {
            switch handle {
            case .moveX, .moveY:
                if let (a, b) = layout.segment(handle) { consider(handle, [a, b], closed: false) }
            case .rotateZ: consider(handle, layout.ringPoints(), closed: true)
            case .scaleUniform: consider(handle, [layout.knob], closed: false)
            }
        }
        return best
    }

    // MARK: Drags

    func beginDrag(_ id: ModelObject.ID, handle: ModelHandle?, at point: CGPoint, grab: SIMD3<Float>,
                   precision: ViewportDragPrecision) {
        guard let object = self[id] else { return }
        selection = id
        activeHandle = handle
        drag = Drag(id: id, handle: handle, before: object.transform, grab: grab, startPoint: point, precision: precision)
        changed()
    }

    func continueDrag(to point: CGPoint, snapping enabled: Bool, camera: ViewportCamera, in size: CGSize) {
        guard let drag, let object = self[drag.id] else { return }
        var rules = drag.precision == .fine ? ModelSnapping.fine : snapping
        if !enabled { rules.isEnabled = false }
        var transform = drag.before
        let ray = camera.ray(through: point, in: size)
        let center = drag.before.translation + SIMD3(0, 0, object.localBounds.center.z * drag.before.scale.z)
        switch drag.handle {
        case nil:
            guard let hit = intersectHorizontal(ray, z: drag.grab.z) else { return }
            let delta = hit - drag.grab
            transform.translation.x += rules.snap(delta.x, rules.move)
            transform.translation.y += rules.snap(delta.y, rules.move)
        case .moveX, .moveY:
            let axis: SIMD3<Float> = drag.handle == .moveX ? SIMD3(1, 0, 0) : SIMD3(0, 1, 0)
            guard let start = closestOnAxis(camera.ray(through: drag.startPoint, in: size), origin: center, axis: axis),
                  let now = closestOnAxis(ray, origin: center, axis: axis) else { return }
            transform.translation += axis * rules.snap(now - start, rules.move)
        case .rotateZ:
            // In the ring's plane, at the object's base.
            let base = object.bounds.min.z
            guard let start = intersectHorizontal(camera.ray(through: drag.startPoint, in: size), z: base),
                  let now = intersectHorizontal(ray, z: base) else { return }
            let a0 = atan2(start.y - center.y, start.x - center.x), a1 = atan2(now.y - center.y, now.x - center.x)
            transform.rotation = drag.before.rotation + rules.snap((a1 - a0).remainder(dividingBy: 2 * .pi), rules.rotate)
        case .scaleUniform:
            guard let middle = camera.project(object.bounds.center, in: size)?.point else { return }
            let ratio = Float(distance(point, middle) / max(distance(drag.startPoint, middle), 1))
            let factor = max(1 + rules.snap(ratio - 1, rules.scale), 0.01)
            transform.scale = drag.before.scale * factor
        }
        apply(transform, to: drag.id)
    }

    func endDrag(cancelled: Bool) {
        guard let drag else { return }
        self.drag = nil
        activeHandle = nil
        if cancelled {
            apply(drag.before, to: drag.id)
        } else if let after = self[drag.id]?.transform, after != drag.before {
            undoStack.append(Change(id: drag.id, before: drag.before, after: after))
            redoStack.removeAll()
        }
        changed()
    }

    public func undo() {
        guard let change = undoStack.popLast() else { return }
        apply(change.before, to: change.id)
        redoStack.append(change)
    }

    public func redo() {
        guard let change = redoStack.popLast() else { return }
        apply(change.after, to: change.id)
        undoStack.append(change)
    }

    // MARK: Geometry

    private func intersectHorizontal(_ ray: ViewportRay, z: Float) -> SIMD3<Float>? {
        guard abs(ray.direction.z) > 1e-6 else { return nil }
        let t = (z - ray.origin.z) / ray.direction.z
        return t > 0 ? ray.point(at: t) : nil
    }

    /// The parameter along an axis line nearest to a ray.
    private func closestOnAxis(_ ray: ViewportRay, origin: SIMD3<Float>, axis: SIMD3<Float>) -> Float? {
        let w = origin - ray.origin
        let b = simd_dot(axis, ray.direction)
        let denominator = 1 - b * b
        guard denominator > 1e-6 else { return nil }
        return (b * simd_dot(ray.direction, w) - simd_dot(axis, w)) / denominator
    }
}

func distance(_ a: CGPoint, _ b: CGPoint) -> CGFloat { ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).squareRoot() }

func distanceToSegment(_ p: CGPoint, _ a: CGPoint, _ b: CGPoint) -> (CGFloat, CGFloat) {
    let ab = CGPoint(x: b.x - a.x, y: b.y - a.y)
    let length = ab.x * ab.x + ab.y * ab.y
    let t = length > 0 ? min(max(((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / length, 0), 1) : 0
    return (distance(p, CGPoint(x: a.x + ab.x * t, y: a.y + ab.y * t)), t)
}

// MARK: The viewport's content and renderer

extension ModelScene: ViewportManipulating {
    public func hitTest(_ point: CGPoint, camera: ViewportCamera, in size: CGSize) -> ViewportHit<ModelHandle, ModelObject.ID> {
        var hit = ViewportHit<ModelHandle, ModelObject.ID>()
        if let (id, surface) = object(at: point, camera: camera, in: size) {
            hit.object = .init(id, isSelected: id == selection, depth: camera.depth(of: surface), isMovable: isEditable)
        }
        if let (handle, distance, depth) = self.handle(at: point, camera: camera, in: size) {
            hit.handle = .init(handle, isOnShape: distance <= HandleLayout.shapeRadius, depth: depth)
        }
        return hit
    }

    public func bounds(of object: ModelObject.ID) -> ViewportBounds? { self[object]?.bounds }

    public func beginDrag(_ target: ViewportDragTarget<ModelHandle, ModelObject.ID>, at point: CGPoint,
                          precision: ViewportDragPrecision) {
        switch target {
        case .handle(let handle):
            guard let id = selection, let object = self[id] else { return }
            beginDrag(id, handle: handle, at: point, grab: object.bounds.center, precision: precision)
        case .object(let id):
            guard let surface = object(at: point, camera: camera, in: viewSize)?.point else { return }
            beginDrag(id, handle: nil, at: point, grab: surface, precision: precision)
        case .camera:
            break
        }
    }

    public func continueDrag(to point: CGPoint, snapping: Bool) {
        continueDrag(to: point, snapping: snapping, camera: camera, in: viewSize)
    }

    public func endDrag() { endDrag(cancelled: false) }
    public func cancelDrag() { endDrag(cancelled: true) }

    public func tap(at point: CGPoint) {
        selection = object(at: point, camera: camera, in: viewSize)?.id
    }

    public func hover(_ target: ViewportDragTarget<ModelHandle, ModelObject.ID>?) { hovered = target }

    public func pencilAction() {
        let all = ModelTool.allCases
        tool = all[(all.firstIndex(of: tool)! + 1) % all.count]
    }
}

extension ModelScene: ViewportRenderer {
    /// The stage, or the objects when there's no stage.
    /// What the home view frames: the objects as they were when one was last added or
    /// removed, or the stage while there are none. Moving objects doesn't move the home view.
    public var bounds: ViewportBounds? {
        framedObjects ?? stage
    }

    /// Everything drawn: the stage and the objects where they are now.
    var drawnBounds: ViewportBounds? {
        objects.map(\.bounds).reduce(stage) { $0?.union($1) ?? $1 }
    }

    /// A printer's plate view looks at the bed's center a quarter of the way up the volume.
    public var homeFocus: SIMD3<Float>? {
        guard framedObjects == nil else { return nil }
        return stage.map { SIMD3($0.center.x, $0.center.y, $0.min.z + $0.size.z * 0.25) }
    }

    public func draw(from camera: ViewportCamera) {
        self.camera = camera
        onDraw?(camera)
    }

    public func surfacePoint(under point: CGPoint, camera: ViewportCamera, in size: CGSize) -> SIMD3<Float>? {
        object(at: point, camera: camera, in: size)?.point
    }

    /// Tells the scene the view's size (the viewport's input view does this through the renderer).
    public func setViewSize(_ size: CGSize) { viewSize = size }
}

extension ModelScene {
    /// A still image of the objects as placed, from `camera` or from the view that fits them
    /// (selection and handles aren't drawn).
    ///
    /// This draws on the main actor; for anything but small images, draw an ``export(named:)``
    /// elsewhere.
    public func snapshot(width: Int, height: Int, camera: ViewportCamera? = nil,
                         style: ViewportSnapshot.Style = ViewportSnapshot.Style()) -> ViewportImage {
        export(named: "").snapshot(width: width, height: height, camera: camera, style: style)
    }

    /// Writes the objects as placed to a USDZ file for AR Quick Look (meters, Y up).
    ///
    /// This writes on the main actor; to write elsewhere, use an ``export(named:)``.
    public func writeUSDZ(to url: URL) throws {
        try export(named: "").writeUSDZ(to: url)
    }
}

