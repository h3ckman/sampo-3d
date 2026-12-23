// SPDX-License-Identifier: MPL-2.0
#if canImport(Darwin)
import Darwin
import Foundation
import Testing
import Sampo3D
@testable import Sampo3DFormats

/// The most heap a thread has seen in use, and whether it's still looking.
private final class HeapSampler: @unchecked Sendable {
    let lock = NSLock()
    var highest = 0
    var running = true
}

/// Bytes malloc has handed out and not had back, in every zone: Swift's and Rust's heaps alike.
private func heapInUse() -> Int {
    var stats = malloc_statistics_t()
    malloc_zone_statistics(nil, &stats)
    return stats.size_in_use
}

/// The most the heap in use grew above where it started while `body` ran, sampled every
/// 50 µs. It counts live allocations, so memory freed earlier and reused counts too, which
/// the process's footprint doesn't show. Other work in the process at the same time counts
/// as well: measure alone.
func peakHeapGrowth<T>(_ body: () throws -> T) rethrows -> (value: T, bytes: Int) {
    let before = heapInUse()
    let sampler = HeapSampler()
    sampler.highest = before
    let thread = Thread {
        while sampler.lock.withLock({ sampler.running }) {
            let now = heapInUse()
            sampler.lock.withLock { sampler.highest = max(sampler.highest, now) }
            usleep(50)
        }
    }
    thread.qualityOfService = QualityOfService.userInteractive
    thread.start()
    let value = try body()
    let after = heapInUse()
    sampler.lock.withLock { sampler.running = false }
    return (value, max(sampler.lock.withLock { sampler.highest }, after) - before)
}

/// Writes a binary STL of a bumpy sphere with `triangles` triangles (rounded to whole rings),
/// a megabyte at a time, so the file is never held whole.
func writeSphereSTL(triangles: Int, to url: URL) throws {
    let segments = Int((Double(triangles) / 2).squareRoot().rounded())
    let rings = max(triangles / (2 * segments), 2)
    func point(_ i: Int, _ j: Int) -> SIMD3<Float> {
        let t = Float.pi * Float(i) / Float(rings), p = 2 * Float.pi * Float(j % segments) / Float(segments)
        let r = 30 * (1 + 0.04 * sin(7 * t) * cos(9 * p))
        return SIMD3(r * sin(t) * cos(p) + 30, r * sin(t) * sin(p) + 30, r * cos(t) + 30)
    }
    FileManager.default.createFile(atPath: url.path, contents: nil)
    let file = try FileHandle(forWritingTo: url)
    defer { try? file.close() }
    var chunk = Data(count: 80)
    var count = UInt32(rings * segments * 2).littleEndian
    withUnsafeBytes(of: &count) { chunk.append(contentsOf: $0) }
    func triangle(_ a: SIMD3<Float>, _ b: SIMD3<Float>, _ c: SIMD3<Float>) throws {
        var record: [Float] = [0, 0, 0, a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z]
        record.withUnsafeMutableBytes { chunk.append(contentsOf: $0) }
        chunk.append(contentsOf: [0, 0])
        if chunk.count > 1 << 20 {
            try file.write(contentsOf: chunk)
            chunk.removeAll(keepingCapacity: true)
        }
    }
    for i in 0..<rings {
        for j in 0..<segments {
            let a = point(i, j), b = point(i, j + 1), c = point(i + 1, j), d = point(i + 1, j + 1)
            try triangle(a, c, b)
            try triangle(b, c, d)
        }
    }
    try file.write(contentsOf: chunk)
}

/// Memory while reading and drawing big models (h3ckman/sampo-3d#69 and #63), as the heap's
/// peak. Other suites run in the same process at the same time and move it, so these run only
/// when asked, alone: `SAMPO3D_MEASURE_MEMORY=1 swift test --filter MemoryTests`. The
/// readers' own heap peaks are checked on every run by `rust/crates/sampo3d-formats/tests/budget.rs`,
/// and the snapshot's buffers by `SnapshotTests`.
@Suite("Memory", .serialized, .enabled(if: ProcessInfo.processInfo.environment["SAMPO3D_MEASURE_MEMORY"] != nil))
struct MemoryTests {
    static let folder: URL = {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Sampo3DMemory-\(getpid())")
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }()

    static func sphere(triangles: Int) throws -> URL {
        let url = folder.appendingPathComponent("Sphere-\(triangles).stl")
        if !FileManager.default.fileExists(atPath: url.path) { try writeSphereSTL(triangles: triangles, to: url) }
        return url
    }

    /// h3ckman/sampo-3d#69's "done when": a million-triangle binary STL to a ~150,000-triangle preview,
    /// under 60 MB at its peak.
    @Test("A million-triangle STL reads to a preview within 60 MB", .enabled(if: ViewportMesh.usesSharedReaders))
    func preview() throws {
        let url = try Self.sphere(triangles: 1_000_000)
        let options = ViewportReadOptions(targetTriangleCount: 150_000)
        let (mesh, peak) = try peakHeapGrowth { try ViewportMesh(contentsOf: url, options: options) }
        print("preview of \(mesh.reducedFrom ?? 0) triangles: \(mesh.triangleCount), peak \(peak / 1_000_000) MB")
        #expect(mesh.reducedFrom == 999_698)
        #expect((100_000...150_000).contains(mesh.triangleCount))
        #expect(mesh.parts[0].normals == nil)
        #expect(peak < 60_000_000, "\(peak) bytes")
    }

    /// The table in h3ckman/sampo-3d#69, before and after: a full read's peak, with normals (the
    /// default) and without.
    @Test("A full read's peak", arguments: [100_000, 300_000, 1_000_000])
    func fullRead(triangles: Int) throws {
        let url = try Self.sphere(triangles: triangles)
        let (count, peak) = try peakHeapGrowth { try ViewportMesh(contentsOf: url).triangleCount }
        let (shared, sharedPeak) = try peakHeapGrowth {
            try ViewportMesh(contentsOf: url, options: ViewportReadOptions(readsNormals: false))
        }
        print("full read, \(count) triangles: peak \(peak / 1_000_000) MB (\(peak / count) B a triangle); " +
              "without normals \(sharedPeak / 1_000_000) MB (\(sharedPeak / count) B a triangle)")
        #expect(shared.triangleCount == count)
        guard ViewportMesh.usesSharedReaders, triangles >= 300_000 else { return }
        // 0.6.0 peaked at about 290 bytes a triangle (h3ckman/sampo-3d#69).
        #expect(peak < count * 200, "\(peak) bytes")
        #expect(sharedPeak < count * 60, "\(sharedPeak) bytes")
    }

    /// h3ckman/sampo-3d#63: one sample a pixel, or strips, hold less while drawing.
    @Test("A 1200-pixel snapshot's peak, whole, with one sample a pixel, and in strips")
    func snapshot() throws {
        let mesh = try ViewportMesh(contentsOf: try Self.sphere(triangles: 100_000))
        func measure(_ sampling: ViewportSnapshot.Sampling, rows: Int?) -> (image: ViewportImage, peak: Int) {
            let (image, peak) = peakHeapGrowth {
                ViewportSnapshot.render(mesh, width: 1200, height: 1200, sampling: sampling, rowsPerStrip: rows)
            }
            return (image, peak)
        }
        let whole = measure(.twoByTwo, rows: nil), single = measure(.single, rows: nil)
        let strips = measure(.twoByTwo, rows: 64)
        print("1200-pixel snapshot: peak \(whole.peak / 1_000_000) MB whole, \(single.peak / 1_000_000) MB " +
              "with one sample, \(strips.peak / 1_000_000) MB in 64-row strips")
        #expect(strips.image == whole.image)
        #expect(whole.peak > ViewportSnapshot.workingBytes(width: 1200, height: 1200) / 2)
        #expect(single.peak < whole.peak / 2)
        #expect(strips.peak < whole.peak / 4)
    }
}
#endif
