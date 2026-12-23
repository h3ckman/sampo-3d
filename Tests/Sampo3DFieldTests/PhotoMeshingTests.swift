// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
import Sampo3DFormats
@testable import Sampo3DField

/// Test inputs written to a temporary folder: a decoder whose density is a sphere of radius 0.5,
/// read from a one-channel triplane holding x² + y² and z², and a signed-distance grid.
struct Fixtures {
    let folder: URL
    let decoder: URL
    let triplane: URL
    let grid: URL
    /// The triplane's numbers, `[3, 1, 32, 32]`.
    let planes: [Float]

    init() throws {
        folder = FileManager.default.temporaryDirectory.appending(path: "sampo3d-field-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let size = 32
        func at(_ i: Int) -> Float { ((Float(i) + 0.5) / Float(size) * 2 - 1) * 0.87 }
        var planes = [Float](repeating: 0, count: 3 * size * size)
        for row in 0..<size {
            for column in 0..<size {
                planes[row * size + column] = at(column) * at(column) + at(row) * at(row)
                planes[size * size + row * size + column] = at(row) * at(row)
            }
        }
        self.planes = planes

        decoder = folder.appending(path: "sphere.decoder.json")
        try Data("""
            { "format": "sampo3d-triplane-decoder", "version": 1, "featureReduction": "concat",
              "layers": [{ "weight": "w", "bias": "b", "inputs": 3, "outputs": 4, "activation": "none" }],
              "outputs": { "density": 0, "color": [1, 2, 3] },
              "densityBias": 0, "densityActivation": "none", "colorActivation": "sigmoid",
              "radius": 0.87, "meshing": { "isoLevel": 0, "resolution": 40 },
              "data": { "file": "sphere.decoder.safetensors" } }
            """.utf8).write(to: decoder)
        var weight = [Float](repeating: 0, count: 12)
        weight[0] = -1
        weight[1] = -1
        try Self.safetensors([("w", [4, 3], weight), ("b", [4], [0.25, 0, 0, 0])])
            .write(to: folder.appending(path: "sphere.decoder.safetensors"))

        triplane = folder.appending(path: "sphere.triplane.json")
        try Data("""
            { "format": "sampo3d-triplane", "version": 1, "shape": [3, 1, 32, 32], "dtype": "F32",
              "planes": [{ "columns": "x", "rows": "y" }, { "columns": "x", "rows": "z" }, { "columns": "y", "rows": "z" }],
              "radius": 0.87, "sampling": { "mode": "bilinear", "alignCorners": false, "padding": "zeros" },
              "upAxis": "z", "data": { "file": "sphere.triplane.safetensors", "tensor": "triplane" } }
            """.utf8).write(to: triplane)
        try Self.safetensors([("triplane", [3, 1, 32, 32], planes)])
            .write(to: folder.appending(path: "sphere.triplane.safetensors"))

        let n = 16
        var distances: [Float] = []
        for i in 0..<n {
            for j in 0..<n {
                for k in 0..<n {
                    let p = SIMD3(Float(i), Float(j), Float(k)) / Float(n - 1) * 2 - 1
                    distances.append((p * p).sum().squareRoot() - 0.7)
                }
            }
        }
        grid = folder.appending(path: "ball.grid.json")
        try Data("""
            { "format": "sampo3d-field-grid", "version": 1, "quantity": "signedDistance",
              "shape": [16, 16, 16], "dtype": "F32", "bounds": { "min": [-1, -1, -1], "max": [1, 1, 1] },
              "isoLevel": 0, "inside": "less", "upAxis": "z",
              "data": { "file": "ball.grid.safetensors", "tensor": "sdf" } }
            """.utf8).write(to: grid)
        try Self.safetensors([("sdf", [16, 16, 16], distances)])
            .write(to: folder.appending(path: "ball.grid.safetensors"))
    }

    /// A safetensors file of F32 tensors.
    static func safetensors(_ tensors: [(String, [Int], [Float])]) -> Data {
        var entries: [String] = []
        var bytes = Data()
        for (name, shape, values) in tensors {
            let start = bytes.count
            for value in values {
                withUnsafeBytes(of: value.bitPattern.littleEndian) { bytes.append(contentsOf: $0) }
            }
            entries.append("\"\(name)\":{\"dtype\":\"F32\",\"shape\":\(shape),\"data_offsets\":[\(start),\(bytes.count)]}")
        }
        let header = Data("{\(entries.joined(separator: ","))}".utf8)
        var file = Data()
        withUnsafeBytes(of: UInt64(header.count).littleEndian) { file.append(contentsOf: $0) }
        return file + header + bytes
    }
}

@Suite struct PhotoMeshingTests {
    @Test func aTriplaneFileBecomesAPrintableMesh() async throws {
        let fixtures = try Fixtures()
        let (mesh, report) = try await PhotoMeshing.mesh(
            triplane: .file(fixtures.triplane), decoder: fixtures.decoder,
            options: PhotoMeshOptions(heightMM: 50, decoder: .cpu))
        #expect(report.isClosed)
        #expect(report.decoder == "CPU")
        #expect(report.resolution == 40)
        #expect(abs((report.boundsMax.z - report.boundsMin.z) - 50) < 1e-3)
        #expect(abs(report.boundsMin.z) < 1e-4)
        #expect(mesh.parts.count == 1)
        #expect(mesh.parts[0].indices.count == report.triangleCount * 3)
        #expect(mesh.sourceUnit == .millimeters)
    }

    @Test func triplaneValuesMatchTheFile() async throws {
        let fixtures = try Fixtures()
        let options = PhotoMeshOptions(heightMM: 30, resolution: 24, decoder: .cpu)
        let fromFile = try await PhotoMeshing.mesh(triplane: .file(fixtures.triplane), decoder: fixtures.decoder,
                                                   options: options)
        let fromValues = try await PhotoMeshing.mesh(
            triplane: .values(fixtures.planes, channels: 1, rows: 32, columns: 32), decoder: fixtures.decoder,
            options: options)
        #expect(fromFile.mesh == fromValues.mesh)
    }

    @Test func automaticSaysWhichDecoderRan() async throws {
        let fixtures = try Fixtures()
        let (_, report) = try await PhotoMeshing.mesh(
            triplane: .file(fixtures.triplane), decoder: fixtures.decoder, options: PhotoMeshOptions(heightMM: 20))
        #expect(report.isClosed)
        #expect(report.decoder == "CPU" || report.decoder.hasSuffix("-bit"))
    }

    @Test func aGridBecomesAPrintableMesh() async throws {
        let fixtures = try Fixtures()
        let (_, report) = try await PhotoMeshing.mesh(grid: fixtures.grid,
                                                      options: PhotoMeshOptions(heightMM: 25, flatBase: false))
        #expect(report.isClosed)
        #expect(report.decoder == "grid")
        #expect(report.decodeDuration == .zero)
    }

    @Test func badInputsSayWhy() async throws {
        let fixtures = try Fixtures()
        await #expect(throws: PhotoMeshError.noSurface) {
            try await PhotoMeshing.mesh(triplane: .file(fixtures.triplane), decoder: fixtures.decoder,
                                        options: PhotoMeshOptions(heightMM: 20, isoLevel: 5, decoder: .cpu))
        }
        await #expect(throws: PhotoMeshError.self) {
            try await PhotoMeshing.mesh(triplane: .file(fixtures.triplane), decoder: fixtures.decoder,
                                        options: PhotoMeshOptions(heightMM: -1, decoder: .cpu))
        }
        await #expect(throws: PhotoMeshError.self) {
            try await PhotoMeshing.mesh(triplane: .values([1, 2], channels: 1, rows: 1, columns: 1),
                                        decoder: fixtures.decoder, options: PhotoMeshOptions(heightMM: 20))
        }
        await #expect(throws: PhotoMeshError.self) {
            try await PhotoMeshing.mesh(grid: fixtures.folder.appending(path: "missing.json"),
                                        options: PhotoMeshOptions(heightMM: 20))
        }
    }

    @Test func aBudgetRefusesBeforeDecoding() async throws {
        let fixtures = try Fixtures()
        await #expect {
            try await PhotoMeshing.mesh(triplane: .file(fixtures.triplane), decoder: fixtures.decoder,
                                        options: PhotoMeshOptions(heightMM: 20, resolution: 256, decoder: .cpu,
                                                                  memoryBudget: 1 << 20))
        } throws: { error in
            guard case PhotoMeshError.overMemoryBudget(let needed, let budget) = error else { return false }
            return needed > 256 * 256 * 256 * 4 && budget == 1 << 20
        }
    }

    @Test func aSidecarOutsideTheManifestFolderIsRefused() async throws {
        let fixtures = try Fixtures()
        let text = try String(contentsOf: fixtures.decoder, encoding: .utf8)
            .replacingOccurrences(of: "\"sphere.decoder.safetensors\"", with: "\"../outside.safetensors\"")
        let escaping = fixtures.folder.appending(path: "escaping.decoder.json")
        try Data(text.utf8).write(to: escaping)
        await #expect {
            try await PhotoMeshing.mesh(triplane: .file(fixtures.triplane), decoder: escaping,
                                        options: PhotoMeshOptions(heightMM: 20, decoder: .cpu))
        } throws: { error in
            guard case PhotoMeshError.badInput(let reason) = error else { return false }
            return reason.contains("inside the manifest's folder")
        }
    }
}
