// SPDX-License-Identifier: MPL-2.0
import Foundation
import Sampo3DFormats
import Sampo3DGeometry
import Testing

/// A box from `low` to `high`, outward faces, eight shared corners, as one part.
private func box(_ low: SIMD3<Float> = .zero, _ high: SIMD3<Float> = SIMD3(10, 10, 10)) -> ViewportMesh {
    let p = [SIMD3(low.x, low.y, low.z), SIMD3(high.x, low.y, low.z), SIMD3(high.x, high.y, low.z), SIMD3(low.x, high.y, low.z),
             SIMD3(low.x, low.y, high.z), SIMD3(high.x, low.y, high.z), SIMD3(high.x, high.y, high.z), SIMD3(low.x, high.y, high.z)]
    let i: [UInt32] = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7]
    return ViewportMesh(parts: [.init(positions: p, indices: i)], format: .stl)
}

/// Each triangle with its own corners, as a scan's seams leave it.
private func split(_ mesh: ViewportMesh) -> ViewportMesh {
    let part = mesh.parts[0]
    let positions = part.indices.map { part.positions[Int($0)] }
    return ViewportMesh(parts: [.init(positions: positions, indices: (0..<UInt32(positions.count)).map { $0 })], format: .stl)
}

private func volume(_ mesh: ViewportMesh) -> Double {
    var sum = 0.0
    for part in mesh.parts {
        for t in stride(from: 0, to: part.indices.count, by: 3) {
            let a = SIMD3<Double>(part.positions[Int(part.indices[t])])
            let b = SIMD3<Double>(part.positions[Int(part.indices[t + 1])])
            let c = SIMD3<Double>(part.positions[Int(part.indices[t + 2])])
            let cross = SIMD3(b.y * c.z - b.z * c.y, b.z * c.x - b.x * c.z, b.x * c.y - b.y * c.x)
            sum += (a * cross).sum()
        }
    }
    return sum / 6
}

/// forge-ios MeshKit's tools through the Swift API (the Rust tests carry every MeshKit case).
@Suite struct MeshToolsTests {
    @Test func seamsWeldIntoOneWatertightPiece() async throws {
        let scan = split(box())
        #expect(try !scan.health.isWatertight)
        let (mesh, report) = try await scan.repaired()
        #expect(report.weldedVertices == 28)
        #expect(report.health.isWatertight)
        #expect(mesh.parts.count == 1 && mesh.parts[0].positions.count == 8)
        #expect(abs(volume(mesh) - 1000) < 1e-6)
    }

    @Test func aCutLeavesAFlatClosedBase() throws {
        let (mesh, report) = try box().cut(by: .horizontal(z: 2.5))
        #expect(report.cappedLoops == 1)
        #expect(abs(report.capArea - 100) < 1e-9)
        #expect(try mesh.health.isWatertight)
        #expect(abs(volume(mesh) - 750) < 1e-6)
        #expect(MeshPlane(point: .zero, normal: .zero) == nil)
    }

    @Test func theSuggestedBaseIsTheLowestFlatRegion() throws {
        let plane = try box().suggestedBase()
        #expect(plane.normal == SIMD3(0, 0, 1))
        #expect(plane.point.z > 0 && plane.point.z <= 2.5)
    }

    @Test func scaleMatchesAMeasuredWidth() throws {
        let b = box(.zero, SIMD3(40, 20, 10))
        let factor = try #require(try b.scaleFactor(toMatch: 42.1, along: .x))
        let scaled = try b.scaled(by: factor)
        let bounds = try #require(scaled.bounds)
        #expect(abs(Double(bounds.max.x - bounds.min.x) - 42.1) < 1e-3)
        #expect(bounds.min.z == 0)
        #expect(try b.scaleFactor(toMatch: 0, along: .x) == nil)
        #expect(throws: MeshToolError.self) { try b.scaled(by: 0) }
    }

    @Test func unitsTurnAndCenteringStands() throws {
        let meters = box(.zero, SIMD3(0.02, 0.03, 0.04))
        let mm = try meters.converted(from: .objectCapture).centeredOnBed()
        let bounds = try #require(mm.bounds)
        let size = bounds.max - bounds.min
        #expect(abs(size.x - 20) < 1e-3 && abs(size.y - 40) < 1e-3 && abs(size.z - 30) < 1e-3)
        #expect(bounds.min.z == 0 && abs(bounds.min.x + 10) < 1e-3)
    }

    @Test func decimationKeepsAFlatBoxAndUnderTheBudgetNothingChanges() async throws {
        let (based, _) = try box().cut(by: .horizontal(z: 3))
        let small = try await based.decimated(to: 12)
        #expect(try small.health.isWatertight)
        #expect(abs(volume(small) - 700) < 1e-6)
        let same = try await box().decimated(to: 1_000)
        #expect(same.parts[0].positions == box().parts[0].positions)
    }

    @Test func badMeshesThrow() {
        let broken = ViewportMesh(parts: [.init(positions: [.zero], indices: [0, 0, 5])], format: .stl)
        #expect(throws: MeshToolError.self) { try broken.health }
    }
}

/// `MeshRecipe` format 1, replayed by the core.
@Suite struct MeshRecipeTests {
    /// forge-ios `spec/examples/mesh-recipe.json`, as the Rust tests keep it.
    static let example = URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().appending(path: "rust/crates/sampo3d-mesh/tests/fixtures/mesh-recipe.json")

    @Test func theSpecExampleDecodesAndReplays() async throws {
        let recipe = try MeshRecipe(json: Data(contentsOf: Self.example))
        #expect(recipe.operations.map(\.name) == ["convertUnits", "repair", "planeCut", "repair", "scale", "centerOnBed"])
        #expect(recipe.provenance.title == "Knob scan")
        guard case .scale(let factor, let reference)? = recipe.operations.dropFirst(4).first else {
            Issue.record("a scale step")
            return
        }
        #expect(factor == 1.027 && reference?.targetMM == 42.1 && reference?.axis == .x)
        // A 3 cm cube in meters, Y up: the cut at −14.3 mm passes below it, so only the turn,
        // the scale and the centering show.
        let source = box(SIMD3(-0.015, 0, -0.015), SIMD3(0.015, 0.03, 0.015))
        let mesh = try await recipe.apply(to: source)
        #expect(try mesh.health.isWatertight)
        let bounds = try #require(mesh.bounds)
        #expect(bounds.min.z == 0)
        #expect(abs(Double(bounds.max.z) - 30 * 1.027) < 1e-3)
    }

    @Test func aRecipeRoundTripsThroughItsFile() throws {
        let recipe = MeshRecipe(
            source: .init(file: "captures/a/model.usdz", capture: "photos", detail: "full", reconstructedOn: "mac"),
            operations: [.convertUnits(.objectCapture), .repair(RepairOptions()),
                         .planeCut(.horizontal(z: 1), suggested: true), .decimate(targetTriangles: 2_000),
                         .scale(factor: 2, reference: ScaleReference(axis: .z, targetMM: 40, source: "typed")),
                         .centerOnBed],
            outputs: ["v1/a.stl"],
            provenance: .init(title: "A", application: "Thingforge", created: Date(timeIntervalSince1970: 1_797_000_000),
                              source: "test"))
        let again = try MeshRecipe(json: recipe.json())
        #expect(again == recipe)
        #expect(throws: DecodingError.self) {
            try JSONDecoder().decode(MeshOperation.self, from: Data(#"{"op":"smooth","iterations":3}"#.utf8))
        }
    }

    @Test func aNewerFormatIsRefused() async throws {
        var recipe = try MeshRecipe(json: Data(contentsOf: Self.example))
        recipe.format = 2
        await #expect(throws: MeshToolError.self) { try await recipe.apply(to: box()) }
    }

    @Test func cancellingTheTaskStopsTheReplay() async throws {
        let recipe = try MeshRecipe(json: Data(contentsOf: Self.example))
        let task = Task {
            withUnsafeCurrentTask { $0?.cancel() }
            return try await recipe.apply(to: box())
        }
        await #expect(throws: CancellationError.self) { try await task.value }
    }
}
