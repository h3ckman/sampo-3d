// SPDX-License-Identifier: MPL-2.0
#if SAMPO3D_FIELD_BORROWED
import CoreML
import CoreVideo
import Foundation
import IOSurface
import Metal
import Sampo3DFieldFFI
import Sampo3DFieldRust
import Sampo3DFormats
import Sampo3DRender

/// The type of the host's numbers.
public enum PhotoSampleType: Sendable, Hashable {
    /// 32-bit floats.
    case float32
    /// 16-bit floats, widened as they're read.
    case float16

    var code: UInt32 { self == .float32 ? UInt32(VKF_SAMPLES_F32) : UInt32(VKF_SAMPLES_F16) }
    var size: Int { self == .float32 ? 4 : 2 }
}

/// What a grid's numbers are.
public enum PhotoGridQuantity: Sendable, Hashable {
    /// A density: inside is greater than the iso level.
    case density
    /// A signed distance: negative inside, so inside is less than the iso level.
    case signedDistance
}

/// A triplane the host holds, laid out `[3, channels, rows, columns]` with TripoSR's planes
/// ((x, y), (x, z), (y, z)) over −radius..radius: read in place, never copied to read it
/// (h3ckman/sampo-3d#94). The memory must be unwritten until the call returns. Its numbers
/// aren't `Sendable`, so it's a type of its own beside ``PhotoTriplane``.
public enum PhotoTriplaneBuffer {
    /// The numbers in the host's Metal buffer, `offset` bytes in, a multiple of 32 (Apple GPUs'
    /// storage-binding alignment): bound on the GPU without a copy. The buffer must be in shared storage and on
    /// ``Sampo3DRender/RenderContext/metalDevice``: set the model's
    /// `MLModelConfiguration.preferredMetalDevice` to it.
    case metalBuffer(any MTLBuffer, offset: Int = 0, sampleType: PhotoSampleType,
                     channels: Int, rows: Int, columns: Int, radius: Float = 0.87)
    /// A Core ML output, shaped `[3, channels, rows, columns]` (leading 1s allowed), float32 or
    /// float16, with contiguous strides. An IOSurface-backed array
    /// (`MLMultiArray(pixelBuffer:shape:)`, as the Neural Engine writes) is bound on the GPU
    /// without a copy too; any other is read in place on the CPU and uploaded to the GPU once, so
    /// pass the MTLBuffer behind it (``metalBuffer(_:offset:sampleType:channels:rows:columns:radius:)``)
    /// to avoid that copy.
    case multiArray(MLMultiArray, radius: Float = 0.87)
}

/// A grid of samples the host holds, z fastest (`[x, y, z]`), from `boundsMin` to `boundsMax`
/// in millimeters, Z up: read in place, never copied (h3ckman/sampo-3d#94). The memory must be
/// unwritten until the call returns.
public enum PhotoGridBuffer {
    /// The samples in the host's Metal buffer (shared storage), `offset` bytes in, a multiple of
    /// a sample's size.
    case metalBuffer(any MTLBuffer, offset: Int = 0, sampleType: PhotoSampleType, shape: SIMD3<Int>,
                     boundsMin: SIMD3<Double>, boundsMax: SIMD3<Double>, isoLevel: Float,
                     quantity: PhotoGridQuantity)
    /// A Core ML output shaped `[x, y, z]` (leading 1s allowed), float32 or float16, with
    /// contiguous strides.
    case multiArray(MLMultiArray, boundsMin: SIMD3<Double>, boundsMax: SIMD3<Double>, isoLevel: Float,
                    quantity: PhotoGridQuantity)
}

/// The host's memory kept alive for a call; the box only crosses to the detached task.
private struct Held<T>: @unchecked Sendable {
    let value: T
}

extension PhotoMeshing {
    /// The host's grid meshed closed and made printable, read in place. `options.resolution`
    /// and `options.decoder` don't apply; `options.isoLevel`, when set, replaces the grid's.
    public static func mesh(grid: PhotoGridBuffer,
                            options: PhotoMeshOptions) async throws -> (mesh: ViewportMesh, report: PhotoMeshReport) {
        let optionsIn = try options.c()
        let held = Held(value: grid)
        let result = try await detachedResult {
            var cOptions = optionsIn
            switch held.value {
            case let .metalBuffer(buffer, offset, sampleType, shape, boundsMin, boundsMax, isoLevel, quantity):
                let count = shape.x * shape.y * shape.z
                let samples = try samples(buffer: buffer, offset: offset, sampleType: sampleType, count: count)
                var vkf = try vkfGrid(samples, shape: shape, boundsMin: boundsMin, boundsMax: boundsMax,
                                      isoLevel: isoLevel, quantity: quantity)
                return try withExtendedLifetime(buffer) { try call { vkf_mesh_grid(&vkf, &cOptions, &$0) } }
            case let .multiArray(array, boundsMin, boundsMax, isoLevel, quantity):
                let (shape, sampleType) = try layout(of: array, dimensions: 3)
                return try array.withUnsafeBytes { bytes in
                    let samples = VKFSamples(values: bytes.baseAddress, metal_buffer: nil, metal_offset: 0,
                                             count: shape.reduce(1, *), sample_type: sampleType.code)
                    var vkf = try vkfGrid(samples, shape: SIMD3(shape[0], shape[1], shape[2]), boundsMin: boundsMin,
                                          boundsMax: boundsMax, isoLevel: isoLevel, quantity: quantity)
                    return try call { vkf_mesh_grid(&vkf, &cOptions, &$0) }
                }
            }
        }
        return output(result)
    }

    /// The host's triplane decoded with `decoder` (a `sampo3d-triplane-decoder` manifest, its
    /// sidecar beside it) on the renderer's GPU context, ``Sampo3DRender/RenderContext/shared``,
    /// so the decode counts against its memory budget; then meshed closed and made printable.
    public static func mesh(triplane: PhotoTriplaneBuffer, decoder: URL,
                            options: PhotoMeshOptions) async throws -> (mesh: ViewportMesh, report: PhotoMeshReport) {
        let (decoderJSON, decoderSidecar) = try read(manifest: decoder)
        guard let context = RenderContext.shared else {
            throw PhotoMeshError.gpu("no GPU context: RenderContext.shared is nil")
        }
        let optionsIn = try options.c()
        let held = Held(value: triplane)
        let result = try await detachedResult {
            var cOptions = optionsIn
            let json = Array(decoderJSON.utf8)
            return try json.withUnsafeBufferPointer { json in
                try decoderSidecar.withUnsafeBytes { sidecar in
                    let mesh = { (vkf: inout VKFTriplane) in
                        try call {
                            vkf_mesh_triplane(context.handle, &vkf, json.baseAddress, json.count,
                                              sidecar.baseAddress?.assumingMemoryBound(to: UInt8.self),
                                              sidecar.count, &cOptions, &$0)
                        }
                    }
                    switch held.value {
                    case let .metalBuffer(buffer, offset, sampleType, channels, rows, columns, radius):
                        let count = 3 * channels * rows * columns
                        var vkf = VKFTriplane(
                            samples: try samples(buffer: buffer, offset: offset, sampleType: sampleType, count: count),
                            channels: try size(channels), rows: try size(rows), columns: try size(columns),
                            radius: radius)
                        return try withExtendedLifetime(buffer) { try mesh(&vkf) }
                    case let .multiArray(array, radius):
                        let (shape, sampleType) = try layout(of: array, dimensions: 4)
                        guard shape[0] == 3 else { throw PhotoMeshError.badInput("a triplane's array starts with 3, not \(shape[0])") }
                        let (channels, rows, columns) = (try size(shape[1]), try size(shape[2]), try size(shape[3]))
                        if let surface = try surfaceBuffer(array, sampleType: sampleType, device: context.metalDevice) {
                            defer { surface.unlock() }
                            var vkf = VKFTriplane(
                                samples: try samples(buffer: surface.buffer, offset: 0, sampleType: sampleType,
                                                     count: shape.reduce(1, *)),
                                channels: channels, rows: rows, columns: columns, radius: radius)
                            return try withExtendedLifetime(array) { try mesh(&vkf) }
                        }
                        return try array.withUnsafeBytes { bytes in
                            var vkf = VKFTriplane(
                                samples: VKFSamples(values: bytes.baseAddress, metal_buffer: nil, metal_offset: 0,
                                                    count: shape.reduce(1, *), sample_type: sampleType.code),
                                channels: channels, rows: rows, columns: columns, radius: radius)
                            return try mesh(&vkf)
                        }
                    }
                }
            }
        }
        return output(result)
    }

    /// Runs `body` off the caller's actor; the result is the core's, read into Swift arrays.
    static func detachedResult(_ body: @escaping @Sendable () throws -> FieldMeshResult) async throws -> FieldMeshResult {
        try await Task.detached(priority: .userInitiated) { try body() }.value
    }

    /// One C call: its result read and freed, or its error as a ``PhotoMeshError``.
    static func call(_ body: (inout OpaquePointer?) -> Int32) throws -> FieldMeshResult {
        var out: OpaquePointer?
        let code = body(&out)
        guard code == VKF_OK, let out else { throw error(code) }
        defer { vkf_mesh_result_destroy(out) }
        var count = 0
        let positions = Array(UnsafeBufferPointer(start: vkf_mesh_result_positions(out, &count), count: count))
        let indices = Array(UnsafeBufferPointer(start: vkf_mesh_result_indices(out, &count), count: count))
        var report = VKFMeshReport()
        guard vkf_mesh_result_report(out, &report) == VKF_OK else { throw error(VKF_ERR_INTERNAL) }
        let decoder = withUnsafeBytes(of: report.decoder) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        let b = report.bounds
        return FieldMeshResult(positions: positions, indices: indices, closed: report.closed,
                               triangleCount: report.triangle_count, bounds: [b.0, b.1, b.2, b.3, b.4, b.5],
                               extractedTriangles: report.extracted_triangles, filledHoles: report.filled_holes,
                               decoder: decoder, resolution: report.resolution, decodeMs: report.decode_ms,
                               extractMs: report.extract_ms, printableMs: report.printable_ms)
    }

    static func error(_ code: Int32) -> PhotoMeshError {
        let message = String(cString: vkf_last_error())
        switch code {
        case VKF_ERR_BAD_INPUT: return .badInput(message)
        case VKF_ERR_BAD_OPTION: return .badOption(message)
        case VKF_ERR_NO_SURFACE: return .noSurface
        case VKF_ERR_GPU: return .gpu(message)
        case VKF_ERR_OVER_MEMORY_BUDGET:
            var needed: UInt64 = 0
            var budget: UInt64 = 0
            vkf_last_error_memory(&needed, &budget)
            return .overMemoryBudget(needed: Int(clamping: needed), budget: Int(clamping: budget))
        default: return .panicked(message)
        }
    }

    static func samples(buffer: any MTLBuffer, offset: Int, sampleType: PhotoSampleType,
                        count: Int) throws -> VKFSamples {
        guard offset >= 0, count >= 0 else { throw PhotoMeshError.badInput("offset \(offset), count \(count)") }
        return VKFSamples(values: nil, metal_buffer: UnsafeRawPointer(Unmanaged.passUnretained(buffer as AnyObject).toOpaque()),
                          metal_offset: UInt64(offset), count: count, sample_type: sampleType.code)
    }

    static func size(_ n: Int) throws -> UInt32 {
        guard let value = UInt32(exactly: n), value > 0 else { throw PhotoMeshError.badInput("a size of \(n)") }
        return value
    }

    static func vkfGrid(_ samples: VKFSamples, shape: SIMD3<Int>, boundsMin: SIMD3<Double>, boundsMax: SIMD3<Double>,
                        isoLevel: Float, quantity: PhotoGridQuantity) throws -> VKFGrid {
        VKFGrid(samples: samples, shape: (try size(shape.x), try size(shape.y), try size(shape.z)),
                min: (boundsMin.x, boundsMin.y, boundsMin.z), max: (boundsMax.x, boundsMax.y, boundsMax.z),
                iso_level: isoLevel,
                inside: quantity == .density ? UInt32(VKF_INSIDE_GREATER) : UInt32(VKF_INSIDE_LESS))
    }

    /// The array's shape without leading 1s (`dimensions` long) and its type, checking its
    /// strides are contiguous, z fastest.
    static func layout(of array: MLMultiArray, dimensions: Int) throws -> ([Int], PhotoSampleType) {
        let sampleType: PhotoSampleType
        switch array.dataType {
        case .float32: sampleType = .float32
        case .float16: sampleType = .float16
        default: throw PhotoMeshError.badInput("an array of \(array.dataType.rawValue); float32 or float16")
        }
        var shape = array.shape.map(\.intValue)
        var strides = array.strides.map(\.intValue)
        while shape.count > dimensions, shape.first == 1 {
            shape.removeFirst()
            strides.removeFirst()
        }
        guard shape.count == dimensions else {
            throw PhotoMeshError.badInput("an array shaped \(array.shape); \(dimensions) dimensions")
        }
        var expected = 1
        for (side, stride) in zip(shape, strides).reversed() {
            guard stride == expected else {
                throw PhotoMeshError.badInput("the array's strides \(array.strides) aren't contiguous (padded rows?)")
            }
            expected *= side
        }
        return (shape, sampleType)
    }

    /// An IOSurface-backed array's surface as a Metal buffer on `device`, locked for reading:
    /// nil for an array that isn't IOSurface-backed.
    static func surfaceBuffer(_ array: MLMultiArray, sampleType: PhotoSampleType,
                              device: (any MTLDevice)?) throws -> LockedSurface? {
        guard let pixelBuffer = array.pixelBuffer else { return nil }
        guard let device else { throw PhotoMeshError.gpu("the renderer has no Metal device") }
        guard let surface = CVPixelBufferGetIOSurface(pixelBuffer)?.takeUnretainedValue() else { return nil }
        guard CVPixelBufferLockBaseAddress(pixelBuffer, .readOnly) == kCVReturnSuccess,
              let base = CVPixelBufferGetBaseAddress(pixelBuffer) else {
            throw PhotoMeshError.badInput("the array's IOSurface couldn't be locked")
        }
        let locked = LockedSurface(pixelBuffer: pixelBuffer, buffer: nil)
        let rowBytes = CVPixelBufferGetWidth(pixelBuffer) * sampleType.size
        // Metal wraps whole pages: an IOSurface is mapped in whole pages from a page-aligned
        // base, so its last page is the surface's to read, and the binding covers only the
        // numbers.
        let page = Int(getpagesize())
        let length = IOSurfaceGetAllocSize(surface).roundedUp(toMultipleOf: page)
        guard CVPixelBufferGetBytesPerRow(pixelBuffer) == rowBytes else {
            locked.unlock()
            throw PhotoMeshError.badInput("the IOSurface's rows are padded to \(CVPixelBufferGetBytesPerRow(pixelBuffer)) bytes, not \(rowBytes)")
        }
        guard Int(bitPattern: base) % page == 0, length % page == 0,
              let buffer = device.makeBuffer(bytesNoCopy: base, length: length, options: .storageModeShared,
                                             deallocator: nil) else {
            locked.unlock()
            throw PhotoMeshError.badInput("Metal couldn't wrap the IOSurface (\(length) bytes at \(base)) without a copy")
        }
        return LockedSurface(pixelBuffer: pixelBuffer, buffer: buffer)
    }

    /// An IOSurface locked for reading, and the Metal buffer over it.
    struct LockedSurface {
        let pixelBuffer: CVPixelBuffer
        let buffer: (any MTLBuffer)!

        func unlock() { CVPixelBufferUnlockBaseAddress(pixelBuffer, .readOnly) }
    }
}

extension PhotoMeshOptions {
    func c() throws -> VKFMeshOptions {
        let o = try ffi()
        let decoder: Int32 = switch o.decoder {
        case .automatic: VKF_DECODER_AUTOMATIC
        case .gpu: VKF_DECODER_GPU
        case .gpuHalf: VKF_DECODER_GPU_HALF
        case .cpu: VKF_DECODER_CPU
        }
        return VKFMeshOptions(has_resolution: o.resolution != nil, resolution: o.resolution ?? 0,
                              has_iso_level: o.isoLevel != nil, iso_level: o.isoLevel ?? 0,
                              height_mm: o.heightMm, flat_base: o.flatBase, decoder: UInt32(decoder),
                              has_memory_budget: o.memoryBudget != nil, memory_budget: o.memoryBudget ?? 0)
    }
}
private extension Int {
    func roundedUp(toMultipleOf step: Int) -> Int { (self + step - 1) / step * step }
}
#endif
