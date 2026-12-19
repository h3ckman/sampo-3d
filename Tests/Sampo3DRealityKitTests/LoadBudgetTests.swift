// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
import Sampo3D
@testable import Sampo3DFormats
import Sampo3DRealityKit

/// A scan-like mesh: a closed, bumpy sphere 60 mm across with about `triangles` triangles.
func scan(triangles: Int) -> ViewportMesh {
    let segments = Int((Double(triangles) * 2).squareRoot())
    let rings = max(triangles / (2 * segments), 4)
    var positions: [SIMD3<Float>] = []
    positions.reserveCapacity((rings + 1) * segments)
    for i in 0...rings {
        let t = Float.pi * Float(i) / Float(rings)
        for j in 0..<segments {
            let p = 2 * Float.pi * Float(j) / Float(segments)
            let r = 30 * (1 + 0.04 * sin(7 * t) * cos(9 * p))
            positions.append(SIMD3(r * sin(t) * cos(p) + 30, r * sin(t) * sin(p) + 30, r * cos(t) + 30))
        }
    }
    var indices: [UInt32] = []
    indices.reserveCapacity(rings * segments * 6)
    for i in 0..<rings {
        for j in 0..<segments {
            let a = UInt32(i * segments + j), b = UInt32(i * segments + (j + 1) % segments)
            let c = a + UInt32(segments), d = b + UInt32(segments)
            indices += [a, c, b, b, c, d]
        }
    }
    return ViewportMesh(parts: [.init(positions: positions, indices: indices)], format: .stl)
}

/// The mesh as a binary STL.
func binarySTL(_ mesh: ViewportMesh) -> Data {
    let part = mesh.parts[0]
    var data = Data(count: 80)
    var count = UInt32(part.indices.count / 3).littleEndian
    withUnsafeBytes(of: &count) { data.append(contentsOf: $0) }
    var record = [Float](repeating: 0, count: 12)
    data.reserveCapacity(84 + part.indices.count / 3 * 50)
    for t in stride(from: 0, to: part.indices.count, by: 3) {
        for k in 0..<3 {
            let v = part.positions[Int(part.indices[t + k])]
            record[3 + k * 3] = v.x; record[4 + k * 3] = v.y; record[5 + k * 3] = v.z
        }
        record.withUnsafeBytes { data.append(contentsOf: $0) }
        data.append(contentsOf: [0, 0])
    }
    return data
}

/// The mesh as a 3MF (stored, not compressed).
func threeMF(_ mesh: ViewportMesh, to url: URL) throws {
    let part = mesh.parts[0]
    var xml = #"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model"><mesh><vertices>"#
    xml.reserveCapacity(part.positions.count * 60 + part.indices.count * 20)
    for v in part.positions { xml += "<vertex x=\"\(v.x)\" y=\"\(v.y)\" z=\"\(v.z)\"/>" }
    xml += "</vertices><triangles>"
    for t in stride(from: 0, to: part.indices.count, by: 3) {
        xml += "<triangle v1=\"\(part.indices[t])\" v2=\"\(part.indices[t + 1])\" v3=\"\(part.indices[t + 2])\"/>"
    }
    xml += #"</triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#
    let types = #"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#
    let rels = #"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#
    try USDZPackage.write([("[Content_Types].xml", Data(types.utf8)), ("_rels/.rels", Data(rels.utf8)),
                           ("3D/3dmodel.model", Data(xml.utf8))], to: url)
}

/// The longest stretch the main actor was busy, found by asking it every 5 ms.
@MainActor
final class MainActorStalls {
    private(set) var longest: Duration = .zero
    private var task: Task<Void, Never>?

    init() {
        task = Task { @MainActor [weak self] in
            let clock = ContinuousClock()
            while !Task.isCancelled {
                let asked = clock.now
                try? await Task.sleep(for: .milliseconds(5))
                let late = clock.now - asked - .milliseconds(5)
                if let self, late > self.longest { self.longest = late }
            }
        }
    }

    func stop() { task?.cancel() }
}

/// Load-time budgets (docs/plans/first-version.md, "Before a release"): opening a model must
/// never freeze the screen, however big it is. RealityKit's part (building meshes, the first
/// frame) needs an app, so the sample's benchmark and UI tests time it.
@Suite("Load budgets", .serialized)
@MainActor
struct LoadBudgetTests {
    /// The longest the main actor may be busy while a model loads: a few dropped frames, not a
    /// frozen screen. Generous, because CI runs Debug builds on shared machines.
    static let longestStall: Duration = .milliseconds(250)

    @Test("A million-triangle STL and 3MF load without holding up the main actor", arguments: ["stl", "3mf"])
    func millionTriangles(format: String) async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("Scan.\(format)")
        try await Task.detached {
            let mesh = scan(triangles: 1_000_000)
            if format == "stl" { try binarySTL(mesh).write(to: url) } else { try threeMF(mesh, to: url) }
        }.value

        let clock = ContinuousClock()
        let stalls = MainActorStalls()
        defer { stalls.stop() }
        let start = clock.now
        let mesh = try await Task.detached { try ViewportMesh(contentsOf: url) }.value
        let read = clock.now - start
        #expect(mesh.parts.reduce(0) { $0 + $1.indices.count / 3 } >= 990_000)

        let scene = ModelScene(stage: volume)
        await scene.add(mesh, name: "Scan")
        let timings = try #require(scene.loadTimings)
        print("1M-triangle \(format): read \(read), add \(timings.add), longest main-actor stall \(stalls.longest)")
        #expect(stalls.longest < Self.longestStall, "the main actor was busy for \(stalls.longest) at a stretch")
    }
}
