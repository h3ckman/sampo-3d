// SPDX-License-Identifier: MPL-2.0
import Testing
import Sampo3DRender
import simd

/// A grid of `triangles` triangles (rounded to whole rows), unshared as an STL is read: three
/// corners a triangle, each with its normal.
func stlLikeGrid(triangles: Int) -> (positions: [SIMD3<Float>], normals: [SIMD3<Float>], indices: [UInt32]) {
    let side = Int((Double(triangles) / 2).squareRoot().rounded())
    func point(_ x: Int, _ y: Int) -> SIMD3<Float> { SIMD3(Float(x), Float(y), sin(Float(x) / 9) * cos(Float(y) / 7)) }
    var positions: [SIMD3<Float>] = []
    positions.reserveCapacity(side * side * 6)
    for y in 0..<side {
        for x in 0..<side {
            positions += [point(x, y), point(x + 1, y), point(x, y + 1), point(x + 1, y), point(x + 1, y + 1), point(x, y + 1)]
        }
    }
    let normals = [SIMD3<Float>](repeating: SIMD3(0, 0, 1), count: positions.count)
    return (positions, normals, Array(0..<UInt32(positions.count)))
}

@Suite("Uploads", .serialized)
@MainActor
struct UploadTests {
    /// h3ckman/sampo-3d#64: the slow part of adding a mesh runs off the main actor, and what's left on
    /// it is a small fraction. Measured on the same mesh both ways.
    @Test("Adding a 400,000-triangle mesh made off the main actor keeps the main actor's part small")
    func largeMeshOffTheMainActor() async throws {
        guard let context = RenderContext.shared, let scene = RenderScene(context: context) else { return }
        let mesh = stlLikeGrid(triangles: 400_000)
        let clock = ContinuousClock()

        var start = clock.now
        _ = try scene.addMesh(positions: mesh.positions, normals: mesh.normals, indices: mesh.indices)
        let allOnMain = clock.now - start

        start = clock.now
        let prepared = try await Task.detached {
            try RenderMesh(context: context, positions: mesh.positions, normals: mesh.normals, indices: mesh.indices)
        }.value
        let offMain = clock.now - start
        start = clock.now
        let id = try scene.addMesh(prepared)
        let onMain = clock.now - start

        print("400k triangles: addMesh on the main actor \(allOnMain); prepared off it \(offMain), then \(onMain) on it")
        #expect(id == 2)
        #expect(prepared.gpuBytes == UInt64(mesh.positions.count) * 24 + UInt64(mesh.indices.count) * 4)
        #expect(scene.gpuBytes == 2 * prepared.gpuBytes)
        #expect(onMain < .milliseconds(2), "the main actor's part took \(onMain)")
        #expect(onMain * 10 < allOnMain, "adding a prepared mesh took \(onMain), against \(allOnMain) for all of it")
    }

    @Test("A prepared mesh is checked: normals for each position, and its own context")
    func checks() throws {
        guard let context = RenderContext.shared, let scene = RenderScene(context: context) else { return }
        let triangle: [SIMD3<Float>] = [[0, 0, 0], [1, 0, 0], [0, 1, 0]]
        #expect(throws: RenderError.self) {
            try RenderMesh(context: context, positions: triangle, normals: [[0, 0, 1]], indices: [0, 1, 2])
        }
        #expect(throws: RenderError.self) {
            try RenderMesh(context: context, positions: triangle, indices: [0, 1, 3])
        }
        let mesh = try RenderMesh(context: context, positions: triangle, indices: [0, 1, 2])
        #expect(try scene.addMesh(mesh) == 1)
        #expect(try scene.addMesh(mesh) == 2)
    }
}
