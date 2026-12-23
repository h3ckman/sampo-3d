// SPDX-License-Identifier: MPL-2.0
import Foundation
import Sampo3DFormats
@testable import Sampo3DGeometry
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

/// A UV sphere in `Double`, outward faces, closed, its positions rounded to `Float` as a file
/// gives them: MeshKit's test fixture.
private func sphere(radius r: Double, rings: Int = 24, segments: Int = 48,
                    map: (SIMD3<Double>) -> SIMD3<Double> = { $0 }) -> ViewportMesh {
    var p: [SIMD3<Double>] = [SIMD3(0, 0, r)]
    for i in 1..<rings {
        let t = Double.pi * Double(i) / Double(rings)
        for j in 0..<segments {
            let f = 2 * Double.pi * Double(j) / Double(segments)
            p.append(SIMD3(r * sin(t) * cos(f), r * sin(t) * sin(f), r * cos(t)))
        }
    }
    p.append(SIMD3(0, 0, -r))
    let south = UInt32(p.count - 1)
    func ring(_ i: Int, _ j: Int) -> UInt32 { UInt32(1 + (i - 1) * segments + (j % segments)) }
    var f: [UInt32] = []
    for j in 0..<segments { f += [0, ring(1, j), ring(1, j + 1)] }
    for i in 1..<(rings - 1) {
        for j in 0..<segments {
            let (a, b, c, d) = (ring(i, j), ring(i + 1, j), ring(i + 1, j + 1), ring(i, j + 1))
            f += [a, b, c, a, c, d]
        }
    }
    for j in 0..<segments { f += [south, ring(rings - 1, j + 1), ring(rings - 1, j)] }
    return ViewportMesh(parts: [.init(positions: p.map { SIMD3<Float>(map($0)) }, indices: f)], format: .obj)
}

/// `mesh` without the triangles whose centers satisfy `drop`, every triangle with its own corners.
private func punchedAndSplit(_ mesh: ViewportMesh, drop: (SIMD3<Float>) -> Bool) -> ViewportMesh {
    let part = mesh.parts[0]
    var positions: [SIMD3<Float>] = []
    for t in stride(from: 0, to: part.indices.count, by: 3) {
        let corners = (0..<3).map { part.positions[Int(part.indices[t + $0])] }
        if drop((corners[0] + corners[1] + corners[2]) / 3) { continue }
        positions += corners
    }
    return ViewportMesh(parts: [.init(positions: positions, indices: (0..<UInt32(positions.count)).map { $0 })], format: .obj)
}

/// forge-ios MeshKit's tools through the Swift API (the Rust tests carry every MeshKit case).
@Suite struct MeshToolsTests {
    @Test func aMeshFromTheCoreWithFloatsLeftOverIsAnError() {
        let error = #expect(throws: MeshToolError.self) {
            try box().like(positions: [0, 0, 0, 1, 1], indices: [], from: "repair")
        }
        #expect(error == .panicked("the core's mesh from repair has 5 position floats, not three per position"))
    }

    @Test func aMeshFromTheCoreKeepsTheSourcesUnitAndFormat() throws {
        let source = ViewportMesh(parts: [], sourceUnit: .inches, format: .obj)
        let mesh = try source.like(positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2], from: "repair")
        #expect(mesh.parts.map(\.positions) == [[[0, 0, 0], [1, 0, 0], [0, 1, 0]]])
        #expect(mesh.parts.map(\.indices) == [[0, 1, 2]])
        #expect(mesh.sourceUnit == .inches && mesh.format == .obj)
    }

    @Test func seamsWeldIntoOneWatertightPiece() async throws {
        let scan = split(box())
        #expect(try !scan.health.isWatertight)
        let (mesh, report) = try await scan.repaired()
        #expect(report.weldedVertices == 28)
        #expect(report.health.isWatertight)
        #expect(mesh.parts.count == 1 && mesh.parts[0].positions.count == 8)
        #expect(abs(volume(mesh) - 1000) < 1e-6)
    }

    @Test func aCutLeavesAFlatClosedBase() async throws {
        let (mesh, report) = try await box().cut(by: .horizontal(z: 2.5))
        #expect(report.cappedLoops == 1)
        #expect(abs(report.capArea - 100) < 1e-9)
        #expect(try mesh.health.isWatertight)
        #expect(abs(volume(mesh) - 750) < 1e-6)
        #expect(MeshPlane(point: .zero, normal: .zero) == nil)
    }

    @Test func theSuggestedBaseIsTheLowestFlatRegion() async throws {
        let plane = try await box().suggestedBase()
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
        let (based, _) = try await box().cut(by: .horizontal(z: 3))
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

    /// `RecipeTests.pipelineAndReplay` as the app runs it: prepared once, the choices applied to
    /// the prepared mesh one call at a time (each rounding to `Float` across the FFI), and the
    /// saved recipe replayed from the source lands on the same mesh.
    @Test func choicesMadeStepByStepReplayToTheSameMesh() async throws {
        let source = punchedAndSplit(sphere(radius: 0.02, rings: 30, segments: 60) { SIMD3($0.x, $0.z, -$0.y) }) { $0.y < -0.018 }
        let preparation: [MeshOperation] = [.convertUnits(.objectCapture), .repair(RepairOptions()),
                                            .decimate(targetTriangles: 2_000)]
        let about = MeshRecipe.Source(file: "captures/a/model.usdz", capture: "objectCapture", detail: "reduced",
                                      reconstructedOn: "device")
        let provenance = MeshRecipe.Provenance(title: "Scan", application: "Thingforge", source: "test")
        let prepared = try await MeshRecipe(source: about, operations: preparation, provenance: provenance).apply(to: source)
        #expect(prepared.triangleCount <= 2_000)
        let cut = try await prepared.suggestedBase()
        let keepPieces = RepairOptions(weldTolerance: 0.001, minimumComponentShare: 0, fillHoles: true)
        let based = try await prepared.cut(by: cut).mesh.repaired(keepPieces).mesh
        let factor = try #require(try based.centeredOnBed().scaleFactor(toMatch: 41, along: .x))
        let finished = try based.scaled(by: factor).centeredOnBed()
        #expect(try finished.health.isWatertight)

        let recipe = MeshRecipe(source: about, operations: preparation + [
            .planeCut(cut, suggested: true), .repair(keepPieces),
            .scale(factor: factor, reference: ScaleReference(axis: .x, targetMM: 41, source: "typed")), .centerOnBed,
        ], provenance: provenance)
        let replayed = try await MeshRecipe(json: recipe.json()).apply(to: source)
        #expect(replayed.triangleCount == finished.triangleCount)
        #expect(abs(volume(replayed) - volume(finished)) <= 1e-6 * volume(finished))
        let a = try #require(replayed.bounds)
        let b = try #require(finished.bounds)
        for axis in 0..<3 {
            #expect(abs(a.min[axis] - b.min[axis]) <= 1e-3 && abs(a.max[axis] - b.max[axis]) <= 1e-3)
        }
    }

    /// MeshKit's own result for the spec recipe on its 30 mm ball (meters, Y up), as
    /// `meshkit_parity.rs` pins it.
    static let meshKitBall = (triangles: 2206, volume: 15181.31725619078, halfWidth: 15.404999655671416,
                              height: 30.091099655671417)

    /// The ball in its own numbers (meters, Y up), the way a scan file holds it.
    static let ball = sphere(radius: 0.015) { SIMD3($0.x, $0.z, -$0.y) }

    /// A saved source read the way a recipe needs it, `.unconverted`, replays to MeshKit's mesh:
    /// once as a USD stage through Model I/O (what Object Capture writes), once as an OBJ through
    /// the core's reader. Read with the default options, the same file comes out in millimeters,
    /// Z up, and the replay converts it a second time.
    @Test(arguments: ["usda", "obj"])
    func aSourceReadUnconvertedReplaysToMeshKitsResult(_ ext: String) async throws {
        let part = Self.ball.parts[0]
        var text = ""
        if ext == "usda" {
            let points = part.positions.map { "(\($0.x), \($0.y), \($0.z))" }.joined(separator: ", ")
            let indices = part.indices.map(String.init).joined(separator: ", ")
            let counts = Array(repeating: "3", count: part.indices.count / 3).joined(separator: ", ")
            text = """
            #usda 1.0
            (
                metersPerUnit = 1
                upAxis = "Y"
            )
            def Mesh "ball"
            {
                int[] faceVertexCounts = [\(counts)]
                int[] faceVertexIndices = [\(indices)]
                point3f[] points = [\(points)]
            }

            """
        } else {
            text = part.positions.map { "v \($0.x) \($0.y) \($0.z)\n" }.joined()
            for t in stride(from: 0, to: part.indices.count, by: 3) {
                text += "f \(part.indices[t] + 1) \(part.indices[t + 1] + 1) \(part.indices[t + 2] + 1)\n"
            }
        }
        let url = FileManager.default.temporaryDirectory.appending(path: "sampo3d-ball-\(UUID().uuidString).\(ext)")
        try Data(text.utf8).write(to: url)
        defer { try? FileManager.default.removeItem(at: url) }

        let recipe = try MeshRecipe(json: Data(contentsOf: MeshRecipeTests.example))
        let source = try ViewportMesh(contentsOf: url, options: .unconverted)
        let mesh = try await recipe.apply(to: source)
        let expected = Self.meshKitBall
        #expect(mesh.triangleCount == expected.triangles)
        #expect(abs(volume(mesh) - expected.volume) <= 1e-6 * expected.volume)
        let bounds = try #require(mesh.bounds)
        #expect(abs(Double(bounds.max.x) - expected.halfWidth) <= 1e-3)
        #expect(abs(Double(bounds.min.y) + expected.halfWidth) <= 1e-3)
        #expect(bounds.min.z == 0 && abs(Double(bounds.max.z) - expected.height) <= 1e-3)

        // Read with the default options, the stage (meters) is already millimeters, Z up:
        // converting it again gives a part a thousand times too big. (An OBJ's default is
        // millimeters, Z up, so for it the two reads agree.)
        if ext == "usda" {
            let twice = try await recipe.apply(to: try ViewportMesh(contentsOf: url))
            #expect(try #require(twice.bounds).max.x * 2 > 1_000)
        }
    }

    @Test func aStepThatJSONCantHoldIsABadRecipe() async throws {
        var recipe = try MeshRecipe(json: Data(contentsOf: Self.example))
        recipe.operations = [.scale(factor: .nan, reference: nil)]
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
