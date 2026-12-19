// SPDX-License-Identifier: MPL-2.0
#if canImport(RealityKit) && canImport(SwiftUI)
import RealityKit
import SwiftUI
import Sampo3D
import Sampo3DFormats

/// Draws a ``ModelScene`` with RealityKit inside the shared viewport: its camera, gestures,
/// home view, and overlays are Sampo3D's.
///
/// ```swift
/// @State private var scene = ModelScene(stage: buildVolume)
/// @State private var camera: ViewportCamera?
///
/// ModelSceneView(scene: scene, camera: $camera)
/// ```
@available(iOS 18, macOS 15, *)
public struct ModelSceneView<Overlay: View>: View {
    private let scene: ModelScene
    @Binding private var camera: ViewportCamera?
    private let overlay: (ViewportProxy) -> Overlay
    @State private var entities = ModelSceneEntities()

    /// - Parameters:
    ///   - scene: The objects to draw and edit.
    ///   - camera: The camera; `nil` shows the home view.
    ///   - overlay: Views over the scene; the standard ones (view cube, axes, scale bar) by default.
    public init(scene: ModelScene, camera: Binding<ViewportCamera?>,
                @ViewBuilder overlay: @escaping (ViewportProxy) -> Overlay) {
        self.scene = scene
        _camera = camera
        self.overlay = overlay
    }

    public var body: some View {
        // Reading the home bounds here brings the viewport up to date when they change.
        let _ = scene.bounds
        ViewportView(camera: $camera, renderer: scene, interaction: scene) { _ in
            RealityView { content in
                content.camera = .virtual
                content.add(entities.root)
                content.add(entities.camera)
                content.add(entities.light)
                entities.attach(to: scene)
                entities.frames = content.subscribe(to: SceneEvents.Update.self) { [entities] _ in
                    entities.didUpdate()
                }
            } update: { _ in
                _ = scene.revision
                entities.sync(scene)
            }
            .onGeometryChange(for: CGSize.self) { $0.size } action: { scene.setViewSize($0) }
        } overlay: { viewport in
            overlay(viewport)
        }
    }
}

@available(iOS 18, macOS 15, *)
extension ModelSceneView where Overlay == ViewportStandardOverlays {
    /// A scene view with the standard overlays.
    public init(scene: ModelScene, camera: Binding<ViewportCamera?>) {
        self.init(scene: scene, camera: camera) { ViewportStandardOverlays($0) }
    }
}

/// A file opened and shown with full navigation, in one line.
///
/// ```swift
/// ModelViewer(url: fileURL)
/// ```
///
/// It reads STL, OBJ, PLY, 3MF, glTF/GLB, and USD (``Sampo3DFormats/ViewportMesh``), shows
/// a progress indicator while reading and the reason if it can't, and lets people orbit, pan,
/// zoom, tap to select a part, and double-tap to fit it. Nothing can be moved.
@available(iOS 18, macOS 15, *)
public struct ModelViewer: View {
    private let source: Source
    @State private var scene: ModelScene?
    @State private var failure: String?
    @State private var camera: ViewportCamera?

    private enum Source {
        case url(URL, ViewportReadOptions)
        case mesh(ViewportMesh, String)
    }

    /// Opens a file (read off the main thread).
    public init(url: URL, options: ViewportReadOptions = ViewportReadOptions()) {
        source = .url(url, options)
    }

    /// Shows a mesh you already have.
    public init(mesh: ViewportMesh, name: String = "") {
        source = .mesh(mesh, name)
    }

    public var body: some View {
        Group {
            if let scene {
                ModelSceneView(scene: scene, camera: $camera)
            } else if let failure {
                ContentUnavailableView {
                    Label(String(localized: "Can't Open the Model", bundle: .module, comment: "Model viewer error"),
                          systemImage: "cube.transparent")
                } description: {
                    Text(failure)
                }
            } else {
                ProgressView()
            }
        }
        .task { await load() }
    }

    private func load() async {
        guard scene == nil, failure == nil else { return }
        let mesh: ViewportMesh, name: String
        switch source {
        case .mesh(let given, let title):
            mesh = given
            name = title
        case .url(let url, let options):
            do {
                mesh = try await Task.detached(priority: .userInitiated) { try ViewportMesh(contentsOf: url, options: options) }.value
            } catch {
                failure = error.localizedDescription
                return
            }
            name = url.deletingPathExtension().lastPathComponent
        }
        let scene = ModelScene()
        scene.isEditable = false
        await scene.add(mesh, name: name)
        scene.selection = nil
        self.scene = scene
    }
}

/// The RealityKit entities for a ``ModelScene``: a root that turns millimeters with Z up into
/// RealityKit's meters with Y up, one entity per object, the handles, a camera, and a light.
@available(iOS 18, macOS 15, *)
@MainActor
final class ModelSceneEntities {
    let root = Entity()
    let camera = PerspectiveCamera()
    let light = DirectionalLight()
    private let handles = Entity()
    private let stage = Entity()
    private var drawnStage: ViewportBounds?
    private var objectEntities: [ModelObject.ID: (entity: Entity, parts: [ModelEntity])] = [:]
    private var handleEntities: [ModelHandle: ModelEntity] = [:]
    private weak var scene: ModelScene?
    /// The subscription to RealityKit's frame updates, for ``ModelScene/loadTimings``.
    var frames: EventSubscription?

    /// Millimeters with Z up to meters with Y up.
    static let rootRotation = simd_quatf(angle: -.pi / 2, axis: SIMD3(1, 0, 0))

    init() {
        root.orientation = Self.rootRotation
        root.scale = SIMD3(repeating: 0.001)
        root.addChild(stage)
        root.addChild(handles)
        light.light.intensity = 2_000
        light.orientation = simd_quatf(angle: -.pi / 3, axis: SIMD3(1, 0.4, 0))
        handleEntities[.moveX] = Self.arrow(color: .systemRed)
        handleEntities[.moveY] = Self.arrow(color: .systemGreen)
        handleEntities[.rotateZ] = Self.ring(color: .systemBlue)
        handleEntities[.scaleUniform] = ModelEntity(mesh: .generateSphere(radius: 0.5),
                                                    materials: [UnlitMaterial(color: .systemYellow)])
        for entity in handleEntities.values { handles.addChild(entity) }
    }

    func attach(to scene: ModelScene) {
        self.scene = scene
        scene.onDraw = { [weak self, weak scene] camera in
            guard let self, let scene else { return }
            self.place(camera)
            self.layoutHandles(scene, camera: camera)
        }
        sync(scene)
        place(scene.camera)
    }

    func sync(_ scene: ModelScene) {
        for (id, entry) in objectEntities where scene[id] == nil {
            entry.entity.removeFromParent()
            objectEntities[id] = nil
        }
        for object in scene.objects {
            let entry = objectEntities[object.id] ?? makeEntity(object, in: scene)
            objectEntities[object.id] = entry
            entry.entity.transform = Transform(matrix: object.transform.matrix)
            let selected = scene.selection == object.id
            let hovered = scene.hovered == .object(object.id)
            for (part, entity) in zip(object.mesh.parts, entry.parts) {
                entity.model?.materials = [Self.material(part.color, selected: selected, hovered: hovered)]
            }
        }
        if scene.stage != drawnStage {
            drawnStage = scene.stage
            for child in Array(stage.children) { child.removeFromParent() }
            if let box = scene.stage { for entity in Self.plate(box) { stage.addChild(entity) } }
        }
        layoutHandles(scene, camera: scene.camera)
    }

    /// An entity for the object, empty until RealityKit has built its meshes, which it does
    /// without holding up the main actor.
    private func makeEntity(_ object: ModelObject, in scene: ModelScene) -> (Entity, [ModelEntity]) {
        let start = ContinuousClock.now
        let entity = Entity()
        root.addChild(entity)
        let id = object.id
        let mesh = object.mesh, name = object.name
        Task { @MainActor [weak self, weak scene] in
            // Copying a big mesh into RealityKit's buffers takes a while, so it happens off the
            // main actor; the descriptors aren't Sendable, but nothing else holds them.
            let descriptors = await Task.detached(priority: .userInitiated) {
                Unchecked(mesh.parts.map { part in
                    var descriptor = MeshDescriptor(name: part.name ?? name)
                    descriptor.positions = MeshBuffers.Positions(part.positions)
                    if let normals = part.normals { descriptor.normals = MeshBuffers.Normals(normals) }
                    descriptor.primitives = .triangles(part.indices)
                    return descriptor
                })
            }.value.value
            var parts: [ModelEntity] = []
            for descriptor in descriptors {
                guard let mesh = try? await MeshResource(from: [descriptor]) else { continue }
                let model = ModelEntity(mesh: mesh, materials: [])
                entity.addChild(model)
                parts.append(model)
            }
            guard let self, let scene, self.objectEntities[id] != nil else { return }
            self.objectEntities[id] = (entity, parts)
            if scene.pendingDraw?.id == id { scene.loadTimings?.meshes = .now - start }
            self.sync(scene)
        }
        return (entity, [])
    }

    /// Records the first frame after the object added last was built.
    func didUpdate() {
        guard let scene, let pending = scene.pendingDraw, scene.loadTimings?.meshes != nil,
              objectEntities[pending.id] != nil else { return }
        scene.loadTimings?.firstFrame = .now - pending.added
        scene.pendingDraw = nil
    }

    /// Places RealityKit's camera where the viewport camera is.
    private func place(_ viewport: ViewportCamera) {
        let m = viewport.transform
        let rotation = simd_quatf(simd_float3x3(SIMD3(m.columns.0.x, m.columns.0.y, m.columns.0.z),
                                                SIMD3(m.columns.1.x, m.columns.1.y, m.columns.1.z),
                                                SIMD3(m.columns.2.x, m.columns.2.y, m.columns.2.z)))
        camera.orientation = Self.rootRotation * rotation
        camera.position = Self.rootRotation.act(viewport.position) * 0.001
        let radius = max(scene?.drawnBounds.map { simd_length($0.size) } ?? 1_000, 100)
        camera.camera.near = max(viewport.distance * 0.001 * 0.01, 0.0005)
        camera.camera.far = (viewport.distance + radius * 4) * 0.001
        camera.camera.fieldOfViewInDegrees = viewport.verticalFieldOfView * 180 / .pi
        light.orientation = camera.orientation * simd_quatf(angle: -0.5, axis: SIMD3(1, 0.3, 0))
    }

    private func layoutHandles(_ scene: ModelScene, camera: ViewportCamera) {
        let layout = scene.handleLayout(camera: camera, in: scene.viewSize)
        for (handle, entity) in handleEntities {
            guard let layout, scene.tool.handles.contains(handle) else { entity.isEnabled = false; continue }
            entity.isEnabled = true
            let highlighted = scene.activeHandle == handle || scene.hovered == .handle(handle)
            entity.components[OpacityComponent.self] = OpacityComponent(opacity: highlighted ? 1 : 0.85)
            switch handle {
            case .moveX, .moveY:
                guard let (a, b) = layout.segment(handle) else { continue }
                entity.position = (a + b) / 2
                entity.scale = SIMD3(repeating: layout.arm)
                entity.orientation = handle == .moveX ? simd_quatf(angle: 0, axis: SIMD3(0, 0, 1))
                    : simd_quatf(angle: .pi / 2, axis: SIMD3(0, 0, 1))
            case .rotateZ:
                entity.position = layout.ringCenter
                entity.scale = SIMD3(layout.ringRadius, layout.ringRadius, layout.arm)
            case .scaleUniform:
                entity.position = layout.knob
                entity.scale = SIMD3(repeating: layout.arm * 0.16)
            }
        }
    }

    // MARK: Looks

    static func material(_ color: SIMD4<Float>?, selected: Bool, hovered: Bool) -> RealityKit.Material {
        var base = color ?? SIMD4(0.55, 0.62, 0.72, 1)
        if selected { base = base * 0.6 + SIMD4(0.0, 0.35, 0.9, 1) * 0.4 }
        if hovered { base = base * 0.85 + SIMD4(1, 1, 1, 1) * 0.15 }
        var material = PhysicallyBasedMaterial()
        func encoded(_ c: Float) -> CGFloat {
            CGFloat(c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1 / 2.4) - 0.055)
        }
        material.baseColor = .init(tint: PlatformColor(red: encoded(base.x), green: encoded(base.y), blue: encoded(base.z), alpha: 1))
        material.roughness = 0.55
        material.metallic = 0.0
        if base.w < 1 { material.blending = .transparent(opacity: .init(floatLiteral: base.w)) }
        return material
    }

    /// A unit arrow along +X centered on the origin: a shaft and a head.
    static func arrow(color: PlatformColor) -> ModelEntity {
        let arrow = ModelEntity()
        let shaft = ModelEntity(mesh: .generateBox(size: SIMD3(0.8, 0.04, 0.04)), materials: [UnlitMaterial(color: color)])
        shaft.position = SIMD3(-0.1, 0, 0)
        let head = ModelEntity(mesh: .generateCone(height: 0.2, radius: 0.07), materials: [UnlitMaterial(color: color)])
        head.position = SIMD3(0.4, 0, 0)
        head.orientation = simd_quatf(angle: -.pi / 2, axis: SIMD3(0, 0, 1))
        arrow.addChild(shaft)
        arrow.addChild(head)
        return arrow
    }

    /// A printer's bed under `box`: a light slab whose top is the plate, with lines every 10 mm
    /// and stronger ones every 50 mm and at the edges.
    static func plate(_ box: ViewportBounds) -> [Entity] {
        let bed = ModelEntity(mesh: .generateBox(size: SIMD3(box.size.x, box.size.y, 1)),
                              materials: [SimpleMaterial(color: .init(white: 0.9, alpha: 1), roughness: 1, isMetallic: false)])
        bed.position = SIMD3(box.center.x, box.center.y, box.min.z - 0.5)
        let lift: Float = 0.1
        func lines(every step: Float, width: Float, edges: Bool, white: CGFloat) -> ModelEntity? {
            var positions: [SIMD3<Float>] = []
            var indices: [UInt32] = []
            func quad(_ a: SIMD2<Float>, _ b: SIMD2<Float>) {
                let base = UInt32(positions.count)
                positions += [SIMD3(a.x, a.y, box.min.z + lift), SIMD3(b.x, a.y, box.min.z + lift),
                              SIMD3(b.x, b.y, box.min.z + lift), SIMD3(a.x, b.y, box.min.z + lift)]
                indices += [base, base + 1, base + 2, base, base + 2, base + 3]
            }
            func marks(_ low: Float, _ high: Float) -> [Float] {
                var values = stride(from: (low / step).rounded(.up) * step, through: high, by: step).filter { $0 > low && $0 < high }
                if edges { values += [low, high] }
                return values
            }
            let half = width / 2
            for x in marks(box.min.x, box.max.x) {
                quad(SIMD2(max(x - half, box.min.x), box.min.y), SIMD2(min(x + half, box.max.x), box.max.y))
            }
            for y in marks(box.min.y, box.max.y) {
                quad(SIMD2(box.min.x, max(y - half, box.min.y)), SIMD2(box.max.x, min(y + half, box.max.y)))
            }
            guard !indices.isEmpty else { return nil }
            var descriptor = MeshDescriptor(name: "plate grid")
            descriptor.positions = MeshBuffers.Positions(positions)
            descriptor.primitives = .triangles(indices)
            guard let mesh = try? MeshResource.generate(from: [descriptor]) else { return nil }
            return ModelEntity(mesh: mesh, materials: [UnlitMaterial(color: .init(white: white, alpha: 1))])
        }
        return [bed] + [lines(every: 10, width: 0.25, edges: false, white: 0.75),
                        lines(every: 50, width: 0.6, edges: true, white: 0.55)].compactMap { $0 }
    }

    /// A flat unit ring in the XY plane.
    static func ring(color: PlatformColor) -> ModelEntity {
        var positions: [SIMD3<Float>] = []
        var indices: [UInt32] = []
        let sides = 96
        for k in 0...sides {
            let a = Float(k) / Float(sides) * 2 * .pi
            positions += [SIMD3(cos(a) * 0.985, sin(a) * 0.985, 0), SIMD3(cos(a) * 1.015, sin(a) * 1.015, 0)]
            if k < sides {
                let i = UInt32(2 * k)
                indices += [i, i + 1, i + 3, i, i + 3, i + 2, i, i + 3, i + 1, i, i + 2, i + 3]
            }
        }
        var descriptor = MeshDescriptor(name: "ring")
        descriptor.positions = MeshBuffers.Positions(positions)
        descriptor.primitives = .triangles(indices)
        let mesh = (try? MeshResource.generate(from: [descriptor])) ?? .generateSphere(radius: 0.01)
        return ModelEntity(mesh: mesh, materials: [UnlitMaterial(color: color)])
    }
}

@available(iOS 18, macOS 15, *)
#Preview("A cube on a plate") {
    @Previewable @State var camera: ViewportCamera?
    let scene = { () -> ModelScene in
        let scene = ModelScene(stage: ViewportBounds(min: .zero, max: SIMD3(235, 235, 250)))
        let v: [SIMD3<Float>] = [SIMD3(0, 0, 0), SIMD3(1, 0, 0), SIMD3(1, 1, 0), SIMD3(0, 1, 0),
                                 SIMD3(0, 0, 1), SIMD3(1, 0, 1), SIMD3(1, 1, 1), SIMD3(0, 1, 1)].map { $0 * 30 }
        let t: [UInt32] = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7]
        scene.add(ViewportMesh(parts: [.init(positions: v, indices: t)], format: .stl), name: "Cube")
        return scene
    }()
    ModelSceneView(scene: scene, camera: $camera)
}

/// Hands a value that isn't `Sendable` from one task to another that becomes its only owner.
struct Unchecked<Value>: @unchecked Sendable {
    let value: Value
    init(_ value: Value) { self.value = value }
}

#if canImport(UIKit)
typealias PlatformColor = UIColor
#else
typealias PlatformColor = NSColor
#endif
#endif
