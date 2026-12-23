// SPDX-License-Identifier: MPL-2.0
#if canImport(Sampo3DRenderFFI)
import CoreGraphics
import Foundation
import OSLog
import os
import Sampo3DRenderFFI
import simd

/// The GPU the renderer draws with: one per process, shared by every view, the plate's and
/// the G-code preview's alike.
public final class RenderContext: @unchecked Sendable {
    /// The `VKRContext` for calls into the C ABI that this API doesn't wrap.
    public let handle: OpaquePointer
    /// The GPU and API, such as "Apple M3 Max (Metal)".
    public let adapterDescription: String

    /// The shared context, made on first use (tens of milliseconds); nil without a usable GPU.
    ///
    /// On iOS, call ``configureShared(processMemoryLimit:)`` before anything uses it, so the
    /// GPU memory budget stays within what iOS lets the app use (<doc:GPUMemoryBudget>).
    public static let shared: RenderContext? = {
        let limit = sharedSetup.withLock { setup in
            setup.made = true
            return setup.processMemoryLimit
        }
        do { return try RenderContext(processMemoryLimit: limit) } catch {
            Logger.render.error("No wgpu context: \(String(describing: error))")
            return nil
        }
    }()

    /// What ``shared`` is made with, and whether it has been.
    private struct SharedSetup {
        var processMemoryLimit: ProcessMemoryLimit?
        var made = false
    }

    private static let sharedSetup = OSAllocatedUnfairLock(initialState: SharedSetup())

    /// Sets the app's memory limit, as the host measured it at launch, for ``shared``: its GPU
    /// memory budget is capped at the smaller of this and Metal's `recommendedMaxWorkingSetSize`,
    /// and GPU creations past 90 % of the cap fail with `VKR_ERR_OUT_OF_MEMORY`
    /// (<doc:GPUMemoryBudget>). Pass nil on the Mac, where the cap is Metal's figure.
    ///
    /// Call it once, early in launch, before anything uses ``shared``; afterwards it throws a
    /// `RenderError` (`VKR_ERR_INVALID_ARGUMENT`) and changes nothing. With a renderer library
    /// from before the budget, a limit throws at once (`VKR_ERR_UNAVAILABLE`), rather than
    /// leaving ``shared`` nil.
    public static func configureShared(processMemoryLimit: ProcessMemoryLimit?) throws {
        #if !SAMPO3D_RENDER_MEMORY_BUDGET
        guard processMemoryLimit == nil else { throw RenderError.withoutMemoryBudget }
        #endif
        try sharedSetup.withLock { setup in
            guard !setup.made else {
                throw RenderError(code: VKR_ERR_INVALID_ARGUMENT,
                                  message: "the shared render context is already made")
            }
            setup.processMemoryLimit = processMemoryLimit
        }
    }

    private init(processMemoryLimit: ProcessMemoryLimit?) throws {
        var out: OpaquePointer?
        #if SAMPO3D_RENDER_MEMORY_BUDGET
        if let processMemoryLimit {
            var bytes = processMemoryLimit.bytes
            try RenderError.check(vkr_context_create(&bytes, &out))
        } else {
            try RenderError.check(vkr_context_create(nil, &out))
        }
        #else
        // A renderer library from before the budget takes no limit; refusing one beats
        // silently opening the device without the cap.
        guard processMemoryLimit == nil else { throw RenderError.withoutMemoryBudget }
        try RenderError.check(vkr_context_create(&out))
        #endif
        guard let out else { throw RenderError(code: VKR_ERR_INTERNAL, message: "no context") }
        handle = out
        var name = [CChar](repeating: 0, count: 256)
        _ = vkr_context_describe(out, &name, name.count)
        adapterDescription = String(decoding: name.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }, as: UTF8.self)
    }

    /// Waits until the GPU has finished what was submitted.
    public func waitIdle() { _ = vkr_context_wait_idle(handle) }
}

/// A renderer call that failed, with the C ABI's code and message. `VKR_ERR_TOO_LARGE` means
/// something was bigger than the GPU or the format holds, such as a mesh over the device's
/// largest buffer or with more indices than 32 bits count; the message names the size and the
/// limit.
public struct RenderError: Error, CustomStringConvertible {
    public let code: Int32
    public let message: String
    public var description: String { "sampo3d_render error \(code): \(message)" }

    static func check(_ code: Int32) throws {
        if code != VKR_OK { throw RenderError(code: code, message: String(cString: vkr_last_error())) }
    }
}

extension Logger {
    static let render = Logger(subsystem: "Sampo3D", category: "render")
}

/// What a frame is drawn from: the platform camera's matrices and the clear colour.
public struct RenderFrame: Sendable, Equatable {
    /// World to camera, rigid.
    public var view: simd_float4x4
    /// Camera to clip, depth 0…1.
    public var projection: simd_float4x4
    /// Linear RGBA.
    public var background: SIMD4<Float>

    public init(view: simd_float4x4, projection: simd_float4x4, background: SIMD4<Float> = SIMD4(0.02, 0.02, 0.025, 1)) {
        self.view = view
        self.projection = projection
        self.background = background
    }

    /// A right-handed perspective projection to depth 0…1, as the renderer expects.
    public static func perspective(verticalFOV: Float, aspect: Float, near: Float, far: Float) -> simd_float4x4 {
        let y = 1 / tan(verticalFOV / 2), x = y / max(aspect, 1e-6)
        let z = far / (near - far)
        return simd_float4x4(columns: (SIMD4(x, 0, 0, 0), SIMD4(0, y, 0, 0), SIMD4(0, 0, z, -1), SIMD4(0, 0, z * near, 0)))
    }

    /// A right-handed view matrix from an eye looking at a target.
    public static func lookAt(eye: SIMD3<Float>, target: SIMD3<Float>, up: SIMD3<Float>) -> simd_float4x4 {
        let f = simd_normalize(target - eye)
        let s = simd_normalize(simd_cross(f, up))
        let u = simd_cross(s, f)
        return simd_float4x4(columns: (SIMD4(s.x, u.x, -f.x, 0), SIMD4(s.y, u.y, -f.y, 0), SIMD4(s.z, u.z, -f.z, 0),
                                       SIMD4(-simd_dot(s, eye), -simd_dot(u, eye), simd_dot(f, eye), 1)))
    }

    var vkr: VKRFrame {
        var frame = VKRFrame()
        vkr_frame_init(&frame)
        var view = view, projection = projection, background = background
        withUnsafeBytes(of: &view) { s in withUnsafeMutableBytes(of: &frame.view) { $0.copyMemory(from: s) } }
        withUnsafeBytes(of: &projection) { s in withUnsafeMutableBytes(of: &frame.projection) { $0.copyMemory(from: s) } }
        withUnsafeBytes(of: &background) { s in withUnsafeMutableBytes(of: &frame.background) { $0.copyMemory(from: s) } }
        return frame
    }
}

/// A shape drawn for a tool's handle, placed by a matrix (docs/spec.md, "Plate drawing").
public struct RenderHandle: Sendable, Equatable {
    public enum Shape: UInt32, Sendable {
        /// Along +X from −0.5 to 0.5.
        case arrow = 0
        /// Flat, radius 1 in the XY plane.
        case ring = 1
        /// Radius 0.5.
        case sphere = 2
        /// Along +X from −0.5 to 0.5, radius 0.5.
        case cylinder = 3
        /// Along +X: base of radius 0.5 at −0.5, tip at 0.5.
        case cone = 4
        /// From −0.5 to 0.5.
        case cube = 5
        /// Radius 1 about +Z, tube radius 0.035.
        case torus = 6
    }

    public var shape: Shape
    public var transform: simd_float4x4
    /// Linear RGBA.
    public var color: SIMD4<Float>

    public init(_ shape: Shape, transform: simd_float4x4, color: SIMD4<Float>) {
        self.shape = shape
        self.transform = transform
        self.color = color
    }
}

/// Translucent triangles over the scene, such as a footprint or a face to lie flat on.
public struct RenderHighlight: Sendable, Equatable {
    /// Three corners a triangle, millimetres.
    public var corners: [SIMD3<Float>]
    /// Linear RGBA with straight alpha.
    public var color: SIMD4<Float>

    public init(corners: [SIMD3<Float>], color: SIMD4<Float>) {
        self.corners = corners
        self.color = color
    }
}

/// The bed's colours (linear RGBA) and how often a grid line is a major one.
public struct RenderBedStyle: Sendable, Equatable {
    public var plate: SIMD4<Float>
    public var minorLine: SIMD4<Float>
    public var majorLine: SIMD4<Float>
    public var volumeEdge: SIMD4<Float>
    /// Every n-th line from the origin is major; 0 makes none major.
    public var majorEvery: UInt32

    /// The renderer's defaults.
    public init() {
        var s = VKRBedStyle()
        vkr_bed_style_init(&s)
        plate = SIMD4(s.plate.0, s.plate.1, s.plate.2, s.plate.3)
        minorLine = SIMD4(s.minor.0, s.minor.1, s.minor.2, s.minor.3)
        majorLine = SIMD4(s.major.0, s.major.1, s.major.2, s.major.3)
        volumeEdge = SIMD4(s.volume.0, s.volume.1, s.volume.2, s.volume.3)
        majorEvery = s.major_every
    }

    var vkr: VKRBedStyle {
        var s = VKRBedStyle()
        s.plate = (plate.x, plate.y, plate.z, plate.w)
        s.minor = (minorLine.x, minorLine.y, minorLine.z, minorLine.w)
        s.major = (majorLine.x, majorLine.y, majorLine.z, majorLine.w)
        s.volume = (volumeEdge.x, volumeEdge.y, volumeEdge.z, volumeEdge.w)
        s.major_every = majorEvery
        return s
    }
}

/// A mesh copied to the GPU (`VKRMesh`), ready to add to scenes in a cheap step.
///
/// Making one is the slow part of adding a mesh: checking the arrays, packing each
/// `SIMD3<Float>` to 12 bytes straight into GPU memory, and the GPU's own copy. It needs only
/// the context, so make it off the main actor, then hand it to ``RenderScene/addMesh(_:)`` on
/// the main actor, which shares its buffers and copies nothing:
///
/// ```swift
/// let mesh = try await Task.detached { try RenderMesh(context: context, positions: p, indices: i) }.value
/// let id = try scene.addMesh(mesh)
/// ```
///
/// On the GPU it costs 12 bytes a vertex of positions, 12 of normals when it has them, and
/// 4 bytes an index. The buffers live until the mesh and every object added from it are gone.
public final class RenderMesh: @unchecked Sendable {
    // Unchecked: the `VKRMesh` never changes after it's made, and adding it to a scene only
    // takes another reference to its buffers, which is safe from any thread.
    public let context: RenderContext
    nonisolated(unsafe) let handle: OpaquePointer

    /// Copies a mesh to the GPU, on any thread. Without normals it's shaded flat, per triangle.
    /// Throws a ``RenderError`` with `VKR_ERR_TOO_LARGE` when an array is bigger than the
    /// device's largest buffer or there are more indices than 32 bits count, and
    /// `VKR_ERR_INVALID_ARGUMENT` when the arrays don't describe a mesh (an index past the
    /// last position, or a normal count that isn't the position count).
    public init(context: RenderContext, positions: [SIMD3<Float>], normals: [SIMD3<Float>]? = nil,
                indices: [UInt32]) throws {
        if let normals, normals.count != positions.count {
            throw RenderError(code: VKR_ERR_INVALID_ARGUMENT,
                              message: "\(normals.count) normals for \(positions.count) positions")
        }
        var out: OpaquePointer?
        // SIMD3<Float> is 16 bytes: four floats a vertex, read in place and packed in Rust.
        let status = positions.withUnsafeBytes { p in
            indices.withUnsafeBufferPointer { i in
                guard let normals else {
                    return vkr_mesh_prepare(context.handle, p.baseAddress?.assumingMemoryBound(to: Float.self), nil,
                                            positions.count, 4, i.baseAddress, i.count, &out)
                }
                return normals.withUnsafeBytes { n in
                    vkr_mesh_prepare(context.handle, p.baseAddress?.assumingMemoryBound(to: Float.self),
                                     n.baseAddress?.assumingMemoryBound(to: Float.self), positions.count, 4,
                                     i.baseAddress, i.count, &out)
                }
            }
        }
        try RenderError.check(status)
        guard let out else { throw RenderError(code: VKR_ERR_INTERNAL, message: "no mesh") }
        self.context = context
        handle = out
    }

    deinit { vkr_mesh_destroy(handle) }

    /// Bytes the mesh holds on the GPU.
    public var gpuBytes: UInt64 { vkr_mesh_gpu_bytes(handle) }
}

/// What's drawn: meshes, the bed, highlights and handles, as the renderer's layers
/// (`VKRScene`). Use it from one thread; views draw it on the main thread.
@MainActor
public final class RenderScene {
    public typealias MeshID = UInt32

    public let context: RenderContext
    /// The `VKRScene`, for layers this API doesn't wrap (G-code).
    public nonisolated(unsafe) let handle: OpaquePointer
    /// Called when something changed that needs a new frame.
    public var onChange: (() -> Void)?

    public init?(context: RenderContext? = .shared) {
        guard let context, let handle = vkr_scene_create() else { return nil }
        self.context = context
        self.handle = handle
    }

    deinit { vkr_scene_destroy(handle) }

    /// Bytes the scene holds on the GPU.
    public var gpuBytes: UInt64 { vkr_scene_gpu_bytes(handle) }

    /// Copies a mesh to the GPU once, on the main actor, and adds it. Without normals (or with
    /// a normal count that isn't the position count) it's shaded flat, per triangle. For a
    /// large mesh, make a ``RenderMesh`` off the main actor and add that instead: this does
    /// both steps here.
    public func addMesh(positions: [SIMD3<Float>], normals: [SIMD3<Float>]? = nil, indices: [UInt32]) throws -> MeshID {
        try addMesh(RenderMesh(context: context, positions: positions,
                               normals: normals?.count == positions.count ? normals : nil, indices: indices))
    }

    /// Adds a mesh already on the GPU. Cheap enough for the main actor: the object shares the
    /// mesh's buffers and nothing is copied. The mesh can be added again, here or to another
    /// scene with the same context.
    public func addMesh(_ mesh: RenderMesh) throws -> MeshID {
        guard mesh.context === context else {
            throw RenderError(code: VKR_ERR_INVALID_ARGUMENT, message: "the mesh was made with another context")
        }
        var id: UInt32 = 0
        try RenderError.check(vkr_scene_add_prepared_mesh(handle, mesh.handle, &id))
        onChange?()
        return id
    }

    public func removeMesh(_ id: MeshID) {
        vkr_scene_remove_mesh(handle, id)
        onChange?()
    }

    public struct MeshFlags: OptionSet, Sendable {
        public let rawValue: UInt32
        public init(rawValue: UInt32) { self.rawValue = rawValue }
        /// Tinted blue with a rim.
        public static let selected = MeshFlags(rawValue: UInt32(VKR_FLAG_SELECTED))
        public static let hovered = MeshFlags(rawValue: UInt32(VKR_FLAG_HOVERED))
        public static let hidden = MeshFlags(rawValue: UInt32(VKR_FLAG_HIDDEN))
    }

    /// Places a mesh, colours it (linear RGBA) and sets its flags.
    public func setMesh(_ id: MeshID, transform: simd_float4x4, color: SIMD4<Float>, flags: MeshFlags = []) {
        var m = transform, c = color
        withUnsafePointer(to: &m) { m in
            withUnsafePointer(to: &c) { c in
                _ = vkr_scene_set_mesh(handle, id, UnsafeRawPointer(m).assumingMemoryBound(to: Float.self),
                                       UnsafeRawPointer(c).assumingMemoryBound(to: Float.self), flags.rawValue)
            }
        }
        onChange?()
    }

    /// Whether a mesh's placed box reaches outside the build volume.
    public func isOutsideVolume(_ id: MeshID) -> Bool { vkr_scene_is_outside_volume(handle, id) }

    /// A plate `size.x` by `size.y` mm from the origin, a grid every `gridStep` mm, and a build
    /// volume `size.z` tall (0: none). Parts of meshes outside it are striped red.
    public func setBed(size: SIMD3<Float>, gridStep: Float, style: RenderBedStyle = RenderBedStyle()) throws {
        var s = style.vkr
        try RenderError.check(vkr_scene_set_bed_styled(context.handle, handle, size.x, size.y, size.z, gridStep, &s))
        onChange?()
    }

    public func setHandles(_ handles: [RenderHandle]) {
        let list = handles.map { h -> VKRHandle in
            var v = VKRHandle()
            v.shape = h.shape.rawValue
            var m = h.transform, c = h.color
            withUnsafeBytes(of: &m) { s in withUnsafeMutableBytes(of: &v.transform) { $0.copyMemory(from: s) } }
            withUnsafeBytes(of: &c) { s in withUnsafeMutableBytes(of: &v.color) { $0.copyMemory(from: s) } }
            return v
        }
        _ = vkr_scene_set_handles(context.handle, handle, list, list.count)
        onChange?()
    }

    public func setHighlights(_ highlights: [RenderHighlight]) throws {
        var floats: [Float] = []
        floats.reserveCapacity(highlights.reduce(0) { $0 + $1.corners.count } * 7)
        for h in highlights {
            let whole = h.corners.count - h.corners.count % 3
            for p in h.corners.prefix(whole) {
                floats += [p.x, p.y, p.z, h.color.x, h.color.y, h.color.z, h.color.w]
            }
        }
        try RenderError.check(vkr_scene_set_highlights(context.handle, handle, floats, floats.count / 7))
        onChange?()
    }

    /// What's under pixel (`x`, `y`) of a target, origin top-left: the mesh and the point hit.
    public func pick(in target: RenderTarget, frame: RenderFrame, x: Float, y: Float) -> (mesh: MeshID, point: SIMD3<Float>)? {
        var input = frame.vkr
        var result = VKRPick()
        var found = false
        guard vkr_target_pick(context.handle, target.handle, handle, &input, x, y, &result, &found) == VKR_OK, found,
              result.layer == vkr_scene_mesh_layer(handle) else { return nil }
        return (result.object, SIMD3(result.point.0, result.point.1, result.point.2))
    }
}

/// Where frames go: a `CAMetalLayer`, or an offscreen image.
@MainActor
public final class RenderTarget {
    public let context: RenderContext
    nonisolated(unsafe) let handle: OpaquePointer
    public private(set) var width: UInt32
    public private(set) var height: UInt32

    /// Draws into a `CAMetalLayer` (as an unretained pointer) that outlives the target.
    public init(context: RenderContext, metalLayer: UnsafeMutableRawPointer, width: UInt32, height: UInt32) throws {
        var out: OpaquePointer?
        try RenderError.check(vkr_target_create_metal_layer(context.handle, metalLayer, width, height, &out))
        guard let out else { throw RenderError(code: VKR_ERR_INTERNAL, message: "no target") }
        self.context = context
        handle = out
        self.width = width
        self.height = height
    }

    /// Draws offscreen, for `image()`.
    public init(context: RenderContext, width: UInt32, height: UInt32) throws {
        var out: OpaquePointer?
        try RenderError.check(vkr_target_create_offscreen(context.handle, width, height, &out))
        guard let out else { throw RenderError(code: VKR_ERR_INTERNAL, message: "no target") }
        self.context = context
        handle = out
        self.width = width
        self.height = height
    }

    deinit { vkr_target_destroy(handle) }

    /// Follows the drawable's size, in pixels.
    public func resize(width: UInt32, height: UInt32) throws {
        guard width != self.width || height != self.height else { return }
        try RenderError.check(vkr_target_resize(context.handle, handle, width, height))
        self.width = width
        self.height = height
    }

    /// Draws one frame of the scene and, for a layer, presents it.
    public func draw(_ scene: RenderScene, frame: RenderFrame) throws {
        var input = frame.vkr
        try RenderError.check(vkr_target_draw(context.handle, handle, scene.handle, &input))
    }

    /// An offscreen target's last frame.
    public func image() throws -> CGImage {
        let count = Int(width) * Int(height) * 4
        var pixels = [UInt8](repeating: 0, count: count)
        try RenderError.check(vkr_target_read_pixels(context.handle, handle, &pixels, count))
        guard let provider = CGDataProvider(data: Data(pixels) as CFData),
              let image = CGImage(width: Int(width), height: Int(height), bitsPerComponent: 8, bitsPerPixel: 32,
                                  bytesPerRow: Int(width) * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { throw RenderError(code: VKR_ERR_INTERNAL, message: "no image") }
        return image
    }
}
#endif
