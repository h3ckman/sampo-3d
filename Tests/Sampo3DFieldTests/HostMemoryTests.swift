// SPDX-License-Identifier: MPL-2.0
#if SAMPO3D_FIELD_BORROWED
import CoreML
import CoreVideo
import Foundation
import Metal
import Testing
import Sampo3DFormats
import Sampo3DRender
@testable import Sampo3DField

/// The host's own memory, read in place (h3ckman/sampo-3d#94): a triplane in a Metal buffer or
/// a Core ML array, or a grid, meshes exactly as the same numbers handed over as values do.
@Suite("Host memory")
struct HostMemoryTests {
    let fixtures: Fixtures
    let options = PhotoMeshOptions(heightMM: 40, decoder: .gpu)

    init() throws {
        fixtures = try Fixtures()
    }

    /// The mesh's positions and triangles, to compare two meshes exactly.
    func shape(_ result: (mesh: ViewportMesh, report: PhotoMeshReport)) -> [[Float]] {
        result.mesh.parts.map { part in part.positions.flatMap { [$0.x, $0.y, $0.z] } + part.indices.map(Float.init) }
    }

    func device() throws -> (any MTLDevice)? {
        RenderContext.shared?.metalDevice
    }

    func buffer(_ device: any MTLDevice, _ bytes: [UInt8], offset: Int = 0) throws -> any MTLBuffer {
        let buffer = try #require(device.makeBuffer(length: offset + bytes.count, options: .storageModeShared))
        bytes.withUnsafeBytes { buffer.contents().advanced(by: offset).copyMemory(from: $0.baseAddress!, byteCount: $0.count) }
        return buffer
    }

    /// The planes as halves, rounded to sixteenths, which halves hold exactly.
    var halves: [Float16] { fixtures.planes.map { Float16(($0 * 16).rounded() / 16) } }

    @Test func aTriplaneInAMetalBufferMeshesAsItsValues() async throws {
        guard let device = try device() else { return }
        let bytes = fixtures.planes.withUnsafeBytes { Array($0) }
        let host = try buffer(device, bytes, offset: 256)
        let inPlace = try await PhotoMeshing.mesh(
            triplane: .metalBuffer(host, offset: 256, sampleType: .float32, channels: 1, rows: 32, columns: 32),
            decoder: fixtures.decoder, options: options)
        let copied = try await PhotoMeshing.mesh(
            triplane: .values(fixtures.planes, channels: 1, rows: 32, columns: 32), decoder: fixtures.decoder,
            options: options)
        #expect(shape(inPlace) == shape(copied))
        #expect(inPlace.report.isClosed)
    }

    @Test func a16BitTriplaneMeshesTheSameFromABufferACoreMLArrayAndAnIOSurface() async throws {
        guard let device = try device() else { return }
        let halves = halves
        let host = try buffer(device, halves.withUnsafeBytes { Array($0) })
        let fromBuffer = try await PhotoMeshing.mesh(
            triplane: .metalBuffer(host, sampleType: .float16, channels: 1, rows: 32, columns: 32),
            decoder: fixtures.decoder, options: options)

        let array = try MLMultiArray(shape: [1, 3, 1, 32, 32], dataType: .float16)
        array.withUnsafeMutableBytes { bytes, _ in
            halves.withUnsafeBytes { bytes.copyMemory(from: $0) }
        }
        let fromArray = try await PhotoMeshing.mesh(triplane: .multiArray(array), decoder: fixtures.decoder,
                                                    options: options)
        #expect(shape(fromArray) == shape(fromBuffer))

        // The Neural Engine's kind: an IOSurface, 32 wide and 3 · 1 · 32 tall.
        var pixelBuffer: CVPixelBuffer?
        let attributes = [kCVPixelBufferIOSurfacePropertiesKey: [:]] as CFDictionary
        #expect(CVPixelBufferCreate(nil, 32, 96, kCVPixelFormatType_OneComponent16Half, attributes, &pixelBuffer)
                == kCVReturnSuccess)
        let surface = try #require(pixelBuffer)
        CVPixelBufferLockBaseAddress(surface, [])
        let rowBytes = CVPixelBufferGetBytesPerRow(surface)
        let base = try #require(CVPixelBufferGetBaseAddress(surface))
        for row in 0..<96 {
            halves[row * 32..<(row + 1) * 32].withUnsafeBytes {
                base.advanced(by: row * rowBytes).copyMemory(from: $0.baseAddress!, byteCount: $0.count)
            }
        }
        CVPixelBufferUnlockBaseAddress(surface, [])
        let onSurface = MLMultiArray(pixelBuffer: surface, shape: [3, 1, 32, 32])
        if rowBytes == 32 * 2 {
            let fromSurface = try await PhotoMeshing.mesh(triplane: .multiArray(onSurface),
                                                          decoder: fixtures.decoder, options: options)
            #expect(shape(fromSurface) == shape(fromBuffer))
        } else {
            // Padded rows can't be read in place, and the call says so rather than copying.
            await #expect(throws: PhotoMeshError.self) {
                try await PhotoMeshing.mesh(triplane: .multiArray(onSurface), decoder: fixtures.decoder,
                                            options: options)
            }
        }
    }

    @Test func aBufferTheCPUCantReadIsRefused() async throws {
        guard let device = try device() else { return }
        let hidden = try #require(device.makeBuffer(length: 3 * 32 * 32 * 4, options: .storageModePrivate))
        await #expect(throws: PhotoMeshError.self) {
            try await PhotoMeshing.mesh(
                triplane: .metalBuffer(hidden, sampleType: .float32, channels: 1, rows: 32, columns: 32),
                decoder: fixtures.decoder, options: options)
        }
    }

    @Test func aGridInHostMemoryMeshesTheSameAs16BitAnd32Bit() async throws {
        guard let device = try device() else { return }
        let n = 16
        var floats: [Float] = []
        for i in 0..<n {
            for j in 0..<n {
                for k in 0..<n {
                    let p = SIMD3(Float(i), Float(j), Float(k)) / Float(n - 1) * 2 - 1
                    floats.append((((p * p).sum().squareRoot() - 0.7) * 16).rounded() / 16)
                }
            }
        }
        let halves = floats.map(Float16.init)
        let host = try buffer(device, floats.withUnsafeBytes { Array($0) })
        let fromBuffer = try await PhotoMeshing.mesh(
            grid: .metalBuffer(host, sampleType: .float32, shape: SIMD3(n, n, n), boundsMin: SIMD3(-1, -1, -1),
                               boundsMax: SIMD3(1, 1, 1), isoLevel: 0, quantity: .signedDistance),
            options: options)
        let array = try MLMultiArray(shape: [NSNumber(value: n), NSNumber(value: n), NSNumber(value: n)],
                                     dataType: .float16)
        array.withUnsafeMutableBytes { bytes, _ in halves.withUnsafeBytes { bytes.copyMemory(from: $0) } }
        let fromHalves = try await PhotoMeshing.mesh(
            grid: .multiArray(array, boundsMin: SIMD3(-1, -1, -1), boundsMax: SIMD3(1, 1, 1), isoLevel: 0,
                              quantity: .signedDistance),
            options: options)
        #expect(shape(fromHalves) == shape(fromBuffer))
        #expect(fromHalves.report.decoder == "grid")
    }

    @Test func aCoreMLArrayOfAnotherTypeIsRefused() async throws {
        let array = try MLMultiArray(shape: [3, 1, 32, 32], dataType: .int32)
        await #expect(throws: PhotoMeshError.self) {
            try await PhotoMeshing.mesh(triplane: .multiArray(array), decoder: fixtures.decoder, options: options)
        }
    }
}
#endif
