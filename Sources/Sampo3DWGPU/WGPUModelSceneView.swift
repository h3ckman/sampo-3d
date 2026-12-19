// SPDX-License-Identifier: MPL-2.0
#if canImport(UIKit) && canImport(Sampo3DRenderFFI)
import OSLog
import QuartzCore
import SwiftUI
import UIKit
import Sampo3D
import Sampo3DFormats
import Sampo3DRealityKit
import Sampo3DRender
import Sampo3DRenderFFI
import simd

/// Draws a `ModelScene` with the wgpu renderer (rust/crates/sampo3d-render)
/// inside the shared viewport: the same scene, camera, gestures, handles and overlays as
/// `ModelSceneView`, drawn into a `CAMetalLayer` instead of a `RealityView`.
public struct WGPUModelSceneView<Overlay: View>: View {
    private let renderer: WGPUPlateRenderer
    @Binding private var camera: ViewportCamera?
    private let overlay: (ViewportProxy) -> Overlay

    /// - Parameters:
    ///   - renderer: Draws its scene (make it once, in `@State`).
    ///   - camera: The camera; `nil` shows the home view.
    ///   - overlay: Views over the scene.
    public init(renderer: WGPUPlateRenderer, camera: Binding<ViewportCamera?>,
                @ViewBuilder overlay: @escaping (ViewportProxy) -> Overlay) {
        self.renderer = renderer
        _camera = camera
        self.overlay = overlay
    }

    public var body: some View {
        let scene = renderer.scene
        ViewportView(camera: $camera, renderer: scene, interaction: scene) { _ in
            WGPUSurface(renderer: renderer)
                .onGeometryChange(for: CGSize.self) { $0.size } action: { scene.setViewSize($0) }
                .onChange(of: scene.revision, initial: true) { renderer.sync() }
        } overlay: { viewport in
            overlay(viewport)
        }
    }
}

extension WGPUModelSceneView where Overlay == ViewportStandardOverlays {
    public init(renderer: WGPUPlateRenderer, camera: Binding<ViewportCamera?>) {
        self.init(renderer: renderer, camera: camera) { ViewportStandardOverlays($0) }
    }
}

/// The shared device (`RenderContext.shared`), as the C ABI's handle.
struct WGPUContext {
    let handle: OpaquePointer
    let description: String

    static var shared: WGPUContext? {
        RenderContext.shared.map { WGPUContext(handle: $0.handle, description: $0.adapterDescription) }
    }
}

struct WGPUError: Error, CustomStringConvertible {
    let code: Int32
    let message: String
    var description: String { "sampo3d_render error \(code): \(message)" }
}

func check(_ code: Int32) throws {
    if code != VKR_OK { throw WGPUError(code: code, message: String(cString: vkr_last_error())) }
}

extension Logger {
    static let wgpu = Logger(subsystem: "Sampo3D", category: "wgpu")
}

/// Keeps the Rust scene in step with a `ModelScene` and draws it once per display frame
/// while something changed, never otherwise.
@MainActor
public final class WGPUPlateRenderer {
    public let scene: ModelScene
    let context: WGPUContext?
    // Released in deinit, which SwiftUI runs on the main thread.
    private nonisolated(unsafe) let handle: OpaquePointer
    private nonisolated(unsafe) var target: OpaquePointer?
    private weak var view: WGPUSurfaceView?
    private nonisolated(unsafe) var displayLink: CADisplayLink?
    private var needsDraw = false
    /// Each object's parts as Rust object ids.
    private var parts: [ModelObject.ID: [UInt32]] = [:]
    private var ids: [UInt32: ModelObject.ID] = [:]
    private var stage: ViewportBounds?

    /// Whether picking draws object ids on the GPU (or leaves it to ModelScene's ray cast).
    public var picksOnGPU = true { didSet { installPicker() } }
    /// Called after each frame is drawn, with the time the draw call took.
    public var onFrame: ((_ seconds: Double) -> Void)?
    /// Called once the first frame with objects in it has finished on the GPU.
    public var onFirstFrame: (() -> Void)?
    private var drewObjects = false

    public init(scene: ModelScene) {
        self.scene = scene
        context = WGPUContext.shared
        handle = vkr_scene_create()!
        scene.onDraw = { [weak self] _ in self?.cameraMoved() }
        installPicker()
    }

    deinit {
        displayLink?.invalidate()
        if let target { vkr_target_destroy(target) }
        vkr_scene_destroy(handle)
    }

    /// The GPU and API, such as "Apple M3 Max (Metal)".
    public var adapterDescription: String { context?.description ?? "no GPU" }

    /// Bytes of mesh data on the GPU.
    public var gpuBytes: UInt64 { vkr_scene_gpu_bytes(handle) }

    private func installPicker() {
        guard picksOnGPU else {
            scene.objectPicker = nil
            return
        }
        scene.objectPicker = { [weak self] (point: CGPoint, camera: ViewportCamera, size: CGSize) -> (id: ModelObject.ID, point: SIMD3<Float>)? in
            self?.pick(point, camera: camera, size: size)
        }
    }

    func attach(_ view: WGPUSurfaceView) {
        self.view = view
        // Another view of the same scene (a RealityKit one, say) may have taken the hooks.
        scene.onDraw = { [weak self] _ in self?.cameraMoved() }
        installPicker()
        displayLink?.invalidate()
        let link = CADisplayLink(target: DisplayLinkProxy(self), selector: #selector(DisplayLinkProxy.step(_:)))
        // Up to 120 Hz on ProMotion screens (with CADisableMinimumFrameDurationOnPhone in the
        // app's Info.plist); the link pauses when nothing changes, so idle costs nothing.
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        link.isPaused = true
        displayLink = link
        requestDraw()
    }

    /// Uploads new objects, drops removed ones, and sets placements, colours and flags.
    func sync() {
        guard let context else { return }
        if scene.stage != stage {
            stage = scene.stage
            let size = scene.stage?.size ?? .zero
            _ = vkr_scene_set_bed(context.handle, handle, size.x, size.y, size.z, 10)
        }
        let present = Set(scene.objects.map(\.id))
        for (id, list) in parts where !present.contains(id) {
            for part in list { vkr_scene_remove_mesh(handle, part); ids[part] = nil }
            parts[id] = nil
        }
        for object in scene.objects {
            if parts[object.id] == nil { upload(object, context: context) }
            var flags: UInt32 = 0
            if scene.selection == object.id { flags |= UInt32(VKR_FLAG_SELECTED) }
            if scene.hovered == .object(object.id) { flags |= UInt32(VKR_FLAG_HOVERED) }
            var matrix = object.transform.matrix
            for (part, id) in zip(object.mesh.parts, parts[object.id] ?? []) {
                var color = part.color ?? SIMD4(0.55, 0.62, 0.72, 1)
                withUnsafePointer(to: &matrix) { m in
                    withUnsafePointer(to: &color) { c in
                        _ = vkr_scene_set_mesh(handle, id, UnsafeRawPointer(m).assumingMemoryBound(to: Float.self),
                                                 UnsafeRawPointer(c).assumingMemoryBound(to: Float.self), flags)
                    }
                }
            }
        }
        updateHandles()
        requestDraw()
    }

    /// Whether any part of an object lies outside the build volume.
    public func isOutsideVolume(_ id: ModelObject.ID) -> Bool {
        (parts[id] ?? []).contains { vkr_scene_is_outside_volume(handle, $0) }
    }

    private func upload(_ object: ModelObject, context: WGPUContext) {
        var list: [UInt32] = []
        for part in object.mesh.parts where !part.indices.isEmpty {
            var id: UInt32 = 0
            // SIMD3<Float> is 16 bytes: four floats a vertex, read in place and packed in Rust.
            let status = part.positions.withUnsafeBytes { positions in
                part.indices.withUnsafeBufferPointer { indices in
                    if let normals = part.normals, normals.count == part.positions.count {
                        return normals.withUnsafeBytes { normals in
                            vkr_scene_add_mesh(context.handle, handle, positions.baseAddress?.assumingMemoryBound(to: Float.self),
                                               normals.baseAddress?.assumingMemoryBound(to: Float.self), part.positions.count, 4,
                                               indices.baseAddress, indices.count, &id)
                        }
                    }
                    return vkr_scene_add_mesh(context.handle, handle, positions.baseAddress?.assumingMemoryBound(to: Float.self), nil,
                                              part.positions.count, 4, indices.baseAddress, indices.count, &id)
                }
            }
            do { try check(status) } catch {
                Logger.wgpu.error("Couldn't upload \(object.name): \(String(describing: error))")
                continue
            }
            list.append(id)
            ids[id] = object.id
        }
        parts[object.id] = list
    }

    private func cameraMoved() {
        updateHandles()
        requestDraw()
    }

    /// The selected object's handles, laid out as `ModelScene` hit-tests them.
    private func updateHandles() {
        var handles: [VKRHandle] = []
        if let layout = scene.handleLayout(camera: scene.camera, in: scene.viewSize) {
            for kind in scene.tool.handles {
                let lit = scene.activeHandle == kind || scene.hovered == .handle(kind)
                func color(_ c: SIMD3<Float>) -> SIMD4<Float> { SIMD4(lit ? c : c * 0.8, 1) }
                switch kind {
                case .moveX, .moveY:
                    guard let (a, b) = layout.segment(kind) else { continue }
                    let turn: Float = kind == .moveX ? 0 : .pi / 2
                    let m = translation((a + b) / 2) * rotationZ(turn) * scale(SIMD3(repeating: layout.arm))
                    handles.append(VKRHandle(m, shape: UInt32(VKR_HANDLE_ARROW), color: color(kind == .moveX ? SIMD3(0.9, 0.15, 0.1) : SIMD3(0.15, 0.75, 0.2))))
                case .rotateZ:
                    let m = translation(layout.ringCenter) * scale(SIMD3(layout.ringRadius, layout.ringRadius, layout.arm))
                    handles.append(VKRHandle(m, shape: UInt32(VKR_HANDLE_RING), color: color(SIMD3(0.15, 0.4, 1))))
                case .scaleUniform:
                    let m = translation(layout.knob) * scale(SIMD3(repeating: layout.arm * 0.16))
                    handles.append(VKRHandle(m, shape: UInt32(VKR_HANDLE_SPHERE), color: color(SIMD3(1, 0.8, 0.1))))
                }
            }
        }
        guard let context else { return }
        _ = vkr_scene_set_handles(context.handle, handle, handles, handles.count)
    }

    /// Gives the scene back when the view goes: picking falls back to its ray cast, and the
    /// display link stops.
    func detach() {
        scene.objectPicker = nil
        scene.onDraw = nil
        displayLink?.invalidate()
        displayLink = nil
        if let target { vkr_target_destroy(target) }
        target = nil
        view = nil
    }

    func requestDraw() {
        needsDraw = true
        displayLink?.isPaused = false
    }

    fileprivate func step(_ link: CADisplayLink) {
        guard needsDraw else {
            link.isPaused = true
            return
        }
        needsDraw = false
        drawFrame()
    }

    private func frame(camera: ViewportCamera, aspect: Float) -> VKRFrame {
        var frame = VKRFrame()
        vkr_frame_init(&frame)
        let radius = max(scene.bounds.map { simd_length($0.size) } ?? 1_000, 100)
        let near = max(camera.distance * 0.01, 0.1), far = camera.distance + radius * 4
        var view = camera.viewMatrix, projection = camera.projectionMatrix(aspectRatio: aspect, near: near, far: far)
        withUnsafeBytes(of: &view) { source in withUnsafeMutableBytes(of: &frame.view) { $0.copyMemory(from: source) } }
        withUnsafeBytes(of: &projection) { source in withUnsafeMutableBytes(of: &frame.projection) { $0.copyMemory(from: source) } }
        return frame
    }

    private func drawFrame() {
        guard let context, let view, view.window != nil else { return }
        let scale = view.contentScaleFactor
        let width = UInt32(max(view.bounds.width * scale, 1)), height = UInt32(max(view.bounds.height * scale, 1))
        do {
            if let target {
                try check(vkr_target_resize(context.handle, target, width, height))
            } else {
                var out: OpaquePointer?
                try check(vkr_target_create_metal_layer(context.handle, Unmanaged.passUnretained(view.metalLayer).toOpaque(), width, height, &out))
                target = out
            }
            var input = frame(camera: scene.camera, aspect: Float(width) / Float(height))
            let start = CACurrentMediaTime()
            try check(vkr_target_draw(context.handle, target, handle, &input))
            onFrame?(CACurrentMediaTime() - start)
            if !drewObjects, !parts.isEmpty {
                drewObjects = true
                _ = vkr_context_wait_idle(context.handle)
                onFirstFrame?()
            }
        } catch {
            Logger.wgpu.error("The wgpu renderer couldn't draw: \(String(describing: error))")
        }
    }

    /// The object under a point (in points) by drawing ids into one pixel.
    private func pick(_ point: CGPoint, camera: ViewportCamera, size: CGSize) -> (id: ModelObject.ID, point: SIMD3<Float>)? {
        guard let context, let target, let view, size.width > 0, size.height > 0 else { return nil }
        let scale = view.contentScaleFactor
        let width = size.width * scale, height = size.height * scale
        var input = frame(camera: camera, aspect: Float(width / height))
        var result = VKRPick()
        var found = false
        guard vkr_target_pick(context.handle, target, handle, &input, Float(point.x * scale), Float(point.y * scale), &result, &found) == VKR_OK,
              found, result.layer == vkr_scene_mesh_layer(handle), let id = ids[result.object] else { return nil }
        return (id, SIMD3(result.point.0, result.point.1, result.point.2))
    }
}

extension VKRHandle {
    init(_ m: simd_float4x4, shape: UInt32, color: SIMD4<Float>) {
        self.init()
        self.shape = shape
        var m = m, color = color
        withUnsafeBytes(of: &m) { source in withUnsafeMutableBytes(of: &transform) { $0.copyMemory(from: source) } }
        withUnsafeBytes(of: &color) { source in withUnsafeMutableBytes(of: &self.color) { $0.copyMemory(from: source) } }
    }
}

private func translation(_ t: SIMD3<Float>) -> simd_float4x4 {
    var m = matrix_identity_float4x4
    m.columns.3 = SIMD4(t, 1)
    return m
}

private func scale(_ s: SIMD3<Float>) -> simd_float4x4 { simd_float4x4(diagonal: SIMD4(s, 1)) }

private func rotationZ(_ a: Float) -> simd_float4x4 {
    simd_float4x4(rows: [SIMD4(cos(a), -sin(a), 0, 0), SIMD4(sin(a), cos(a), 0, 0), SIMD4(0, 0, 1, 0), SIMD4(0, 0, 0, 1)])
}

/// Holds the renderer weakly, so the display link (which retains its target) doesn't keep it alive.
@MainActor
private final class DisplayLinkProxy: NSObject {
    weak var owner: WGPUPlateRenderer?
    init(_ owner: WGPUPlateRenderer) { self.owner = owner }
    @objc func step(_ link: CADisplayLink) {
        guard let owner else { return link.invalidate() }
        owner.step(link)
    }
}

/// A view backed by a `CAMetalLayer` that wgpu draws into.
final class WGPUSurfaceView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    weak var renderer: WGPUPlateRenderer?

    override func layoutSubviews() {
        super.layoutSubviews()
        renderer?.requestDraw()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if let window { contentScaleFactor = window.screen.scale }
        renderer?.requestDraw()
    }
}

struct WGPUSurface: UIViewRepresentable {
    let renderer: WGPUPlateRenderer

    func makeUIView(context: Context) -> WGPUSurfaceView {
        let view = WGPUSurfaceView()
        view.isUserInteractionEnabled = false
        view.renderer = renderer
        renderer.attach(view)
        return view
    }

    func updateUIView(_ view: WGPUSurfaceView, context: Context) {}

    static func dismantleUIView(_ view: WGPUSurfaceView, coordinator: ()) {
        view.renderer?.detach()
    }
}
#endif
