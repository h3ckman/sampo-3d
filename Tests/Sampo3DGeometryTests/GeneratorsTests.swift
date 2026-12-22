// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
import Sampo3DFormats
@testable import Sampo3DGeometry

/// The generators plan's G1 exit check, through Swift: the core's hidden self-test (a 20 mm cube
/// minus a 96-gon of radius 5 mm, 22 mm long) builds watertight with the right volume and bounds.
@Suite struct SelfTestBuild {
    /// 8000 − 20 · (96 / 2) · 5² · sin(2π / 96).
    static let volume = 6430.324898

    @Test func buildsOneWatertightPart() async throws {
        let result = try await Generators.build("core-selftest")
        #expect(result.parts.count == 1)
        let part = try #require(result.parts.first)
        #expect(part.id == "body")
        #expect(part.stats.isWatertight)
        #expect(part.stats.pieceCount == 1)
        #expect(result.findings.isEmpty)
        #expect(result.mesh.parts.count == 1 && result.mesh.parts[0].name == "body")
        // Checked here too, from the indices: every edge is met once each way.
        let mesh = try #require(part.mesh.parts.first)
        #expect(mesh.triangleCount == part.stats.triangleCount)
        #expect(edgesPaired(mesh.indices, vertexCount: mesh.positions.count))
    }

    @Test func hasTheRightVolumeAndBounds() async throws {
        let part = try #require(try await Generators.build("core-selftest").parts.first)
        #expect(abs(part.stats.volume - Self.volume) / Self.volume < 0.001)
        // The volume from Swift, from the positions and indices.
        let mesh = try #require(part.mesh.parts.first)
        #expect(abs(signedVolume(mesh) - Self.volume) / Self.volume < 0.001)
        let bounds = try #require(part.stats.bounds)
        let meshBounds = try #require(mesh.bounds)
        for axis in 0..<3 {
            #expect(abs(bounds.min[axis]) <= 0.001 && abs(bounds.max[axis] - 20) <= 0.001)
            #expect(abs(meshBounds.min[axis]) <= 0.001 && abs(meshBounds.max[axis] - 20) <= 0.001)
        }
    }

    @Test func aCancelledTaskThrowsCancellationError() async {
        let task = Task {
            withUnsafeCurrentTask { $0?.cancel() }
            return try await Generators.build("core-selftest")
        }
        await #expect(throws: CancellationError.self) { try await task.value }
    }

    @Test func buildsFromTheMainActor() async throws {
        let result = try await MainActor.run { Task { try await Generators.build("core-selftest") } }.value
        #expect(result.parts.count == 1)
    }

    @Test func returnsTheFilledValues() async throws {
        let result = try await Generators.build("core-selftest", values: ["size": 30])
        #expect(result.values == ["size": 30, "repeats": 1])
        let bounds = try #require(result.parts.first?.stats.bounds)
        #expect(abs(bounds.max.x - 30) <= 0.001)
        #expect(try await Generators.build("core-selftest").values == ["size": 20, "repeats": 1])
    }

    @Test func warnsWhenThePartIsLargerThanTheBed() async throws {
        let context = GeneratorContext(printer: .init(bed: .init(width: 10, depth: 10, height: 10)))
        let result = try await Generators.build("core-selftest", context: context)
        #expect(result.findings.map(\.key) == ["parts.larger_than_bed"])
        #expect(result.findings.first?.severity == .warning)
    }

    @Test func badValuesThrowTheirFindings() async {
        await #expect(throws: GeneratorError.self) { try await Generators.build("core-selftest", values: ["size": 2]) }
        do {
            _ = try await Generators.build("core-selftest", values: ["size": "big"])
            Issue.record("expected invalid values")
        } catch GeneratorError.invalid(let findings) {
            #expect(findings.map(\.key) == ["values.wrong_type"])
            #expect(findings.first?.settings == ["size"])
        } catch {
            Issue.record("unexpected \(error)")
        }
        await #expect(throws: GeneratorError.unknownGenerator("nope")) { try await Generators.build("nope") }
        await #expect(throws: GeneratorError.self) {
            try await Generators.build("core-selftest", values: ["size": .number(.infinity)])
        }
    }

    private func edgesPaired(_ indices: [UInt32], vertexCount: Int) -> Bool {
        var directed: [SIMD2<UInt32>: Int] = [:]
        for t in stride(from: 0, to: indices.count, by: 3) {
            let tri = [indices[t], indices[t + 1], indices[t + 2]]
            guard tri.allSatisfy({ Int($0) < vertexCount }) else { return false }
            for k in 0..<3 { directed[SIMD2(tri[k], tri[(k + 1) % 3]), default: 0] += 1 }
        }
        return !directed.isEmpty && directed.allSatisfy { edge, count in
            count == 1 && directed[SIMD2(edge.y, edge.x)] == 1
        }
    }

    private func signedVolume(_ part: ViewportMesh.Part) -> Double {
        var sum = 0.0
        for t in stride(from: 0, to: part.indices.count, by: 3) {
            let a = SIMD3<Double>(part.positions[Int(part.indices[t])])
            let b = SIMD3<Double>(part.positions[Int(part.indices[t + 1])])
            let c = SIMD3<Double>(part.positions[Int(part.indices[t + 2])])
            let cross = SIMD3(b.y * c.z - b.z * c.y, b.z * c.x - b.x * c.z, b.x * c.y - b.y * c.x)
            sum += (a * cross).sum()
        }
        return sum / 6
    }
}

@Suite struct GeneratorsCatalog {
    @Test func listsTheShippedGenerators() {
        // The catalog's generators in shelf order; the self-test is never listed.
        #expect(Generators.all.map(\.id) == ["text-keychain", "name-plate", "spacer", "round-holder",
                                              "box-with-lid", "block", "basic-shape"])
        #expect(Generators.manifest("core-selftest") == nil)
        #expect(Generators.coreVersion == "1.0")
    }

    @Test func readsManifests() throws {
        let json = """
        [{"format": 2, "id": "spacer", "version": 3, "core": "1.0", "title": "Spacer",
          "summary": "A round spacer.", "category": "parts", "keywords": ["spacer", "washer"],
          "settings": {"type": "object", "properties": {"height": {"type": "number", "title": "Height"}},
                       "additionalProperties": false},
          "form": {"groups": []}, "outputs": [{"id": "spacer", "title": "Spacer"}]}]
        """
        let manifests = Generators.manifests(fromJSON: json)
        let manifest = try #require(manifests.first)
        #expect(manifest.id == "spacer" && manifest.version == 3 && manifest.core == "1.0")
        #expect(manifest.title == "Spacer" && manifest.summary == "A round spacer." && manifest.category == "parts")
        #expect(manifest.keywords == ["spacer", "washer"])
        #expect(manifest.value.object?["settings"]?.object?["properties"]?.object?["height"]?.object?["title"] == "Height")
        #expect(Generators.manifests(fromJSON: "not json").isEmpty)
    }

    @Test func buildsANameKeychainWithItsDefaults() async throws {
        #expect(await Generators.check("text-keychain").isEmpty)
        let result = try await Generators.build("text-keychain")
        #expect(result.parts.count == 1)
        let part = try #require(result.parts.first)
        #expect(part.stats.isWatertight)
        #expect(part.stats.pieceCount == 1)
        #expect(part.stats.volume > 0)
    }

    @Test func buildsANamePlateThatFollowsTheLetters() async throws {
        let values: GeneratorValues = ["text": "Mia", "shape": "follow_letters"]
        #expect(await Generators.check("name-plate", values: values).filter(\.isError).isEmpty)
        let result = try await Generators.build("name-plate", values: values)
        #expect(!result.parts.isEmpty)
        for part in result.parts {
            #expect(part.stats.isWatertight, "\(part.id)")
            #expect(part.stats.volume > 0, "\(part.id)")
        }
        #expect(result.values["text"] == "Mia" && result.values["shape"] == "follow_letters")
    }

    @Test func checksOnTheBuildThreads() async {
        // The async check answers as the synchronous one does, from the main actor too.
        let values: GeneratorValues = ["text": "Thingforge Workshop", "shape": "follow_letters"]
        // From async code, the synchronous one is reached only through a synchronous closure.
        let checkHere: () -> [GeneratorFinding] = { Generators.check("name-plate", values: values) }
        let synchronous = checkHere()
        let fromMain = await MainActor.run { Task { await Generators.check("name-plate", values: values) } }.value
        #expect(fromMain == synchronous)
        #expect(await Generators.check("core-selftest", values: ["size": 2]).map(\.key) == ["values.below_minimum"])
        #expect(await Generators.check("no-such-generator").map(\.key) == ["generator.unknown"])
        // Many at once all answer.
        let all = await withTaskGroup(of: [GeneratorFinding].self) { group in
            for size in stride(from: 1.0, through: 40.0, by: 1.0) {
                group.addTask { await Generators.check("core-selftest", values: ["size": .number(size)]) }
            }
            return await group.reduce(into: [[GeneratorFinding]]()) { $0.append($1) }
        }
        #expect(all.count == 40)
    }

    @Test func checksAnUnknownGenerator() {
        let findings = Generators.check("no-such-generator")
        #expect(findings == [GeneratorFinding(severity: .error, key: "generator.unknown",
                                              arguments: ["id": "no-such-generator"])])
        #expect(findings.first?.isError == true)
    }

    @Test func checksValues() {
        #expect(Generators.check("core-selftest").isEmpty)
        #expect(Generators.check("core-selftest", values: ["size": 50]).isEmpty)
        let low = Generators.check("core-selftest", values: ["size": 2])
        #expect(low.map(\.key) == ["values.below_minimum"])
        #expect(low.first?.settings == ["size"])
        #expect(Generators.check("core-selftest", values: ["colour": "red"]).map(\.key) == ["values.unknown_setting"])
        #expect(Generators.check("core-selftest", values: ["size": .number(.nan)]).map(\.key) == ["values.not_json"])
    }
}

/// The generators' conformance vectors (forge D-61), the same files the Rust core's
/// `tests/vectors.rs` checks, built here through the Swift API on this platform (macOS, or an
/// iOS Simulator in CI): each case's volume, bounds and piece count, within the file's
/// tolerances (volume relative, bounds in millimeters). They're read from the package
/// directory by path, as the fonts' files are above, so the Rust and Swift tests share one copy.
@Suite struct GeneratorVectors {
    static let folder = URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().appending(path: "rust/crates/sampo3d-catalog/tests/vectors")

    struct File: Decodable {
        struct Tolerance: Decodable { var volume: Double; var bounds: Double }
        struct Case: Decodable {
            struct Expected: Decodable {
                struct Bounds: Decodable { var min: [Double]; var max: [Double] }
                var volume: Double
                var bounds: Bounds
                var pieces: Int
            }
            var id: String
            var values: GeneratorValues
            var expected: Expected
        }
        var generator: String
        var tolerance: Tolerance
        var cases: [Case]
    }

    static func files() throws -> [File] {
        let urls = try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "json" }.sorted { $0.lastPathComponent < $1.lastPathComponent }
        return try urls.map { try JSONDecoder().decode(File.self, from: Data(contentsOf: $0)) }
    }

    @Test func everyCaseHoldsOnThisPlatform() async throws {
        let files = try Self.files()
        #expect(Set(files.map(\.generator)) == ["text-keychain", "name-plate", "spacer", "round-holder",
                                                 "box-with-lid", "block", "basic-shape"])
        var worstVolume = 0.0, worstBounds = 0.0, worstBoundsRelative = 0.0
        for file in files {
            #expect(!file.cases.isEmpty, "\(file.generator)")
            for test in file.cases {
                let name = "\(file.generator)/\(test.id)"
                let result = try await Generators.build(file.generator, values: test.values)
                // The whole build, as the core measures it: volumes and pieces summed, one box.
                let volume = result.parts.map(\.stats.volume).reduce(0, +)
                let pieces = result.parts.map(\.stats.pieceCount).reduce(0, +)
                let boxes = result.parts.compactMap(\.stats.bounds)
                let low = boxes.map(\.min).reduce(SIMD3(repeating: .infinity)) { pointwiseMin($0, $1) }
                let high = boxes.map(\.max).reduce(SIMD3(repeating: -.infinity)) { pointwiseMax($0, $1) }
                let e = test.expected
                let volumeDifference = abs(volume - e.volume) / e.volume
                worstVolume = max(worstVolume, volumeDifference)
                #expect(volumeDifference <= file.tolerance.volume, "\(name): volume \(volume), expected \(e.volume)")
                #expect(pieces == e.pieces, "\(name): \(pieces) pieces, expected \(e.pieces)")
                let watertight = result.parts.allSatisfy { $0.stats.isWatertight }
                #expect(watertight, "\(name): not watertight")
                #expect(!boxes.isEmpty, "\(name)")
                for (got, expected, end) in [(low, e.bounds.min, "min"), (high, e.bounds.max, "max")] {
                    for axis in 0..<3 {
                        let difference = abs(Double(got[axis]) - expected[axis])
                        worstBounds = max(worstBounds, difference)
                        if expected[axis] != 0 {
                            worstBoundsRelative = max(worstBoundsRelative, difference / abs(expected[axis]))
                        }
                        #expect(difference <= file.tolerance.bounds,
                                "\(name): bounds.\(end)[\(axis)] \(got[axis]), expected \(expected[axis])")
                    }
                }
            }
        }
        print("VECTORS worst volume difference \(worstVolume) (relative), bounds \(worstBounds) mm"
              + " (\(worstBoundsRelative) relative)")
    }
}

/// The fonts the text generators draw: the bundled ones, and the device's own once registered.
@Suite struct GeneratorFonts {
    /// Pacifico's file in the repo, which the core also compiles in.
    static let pacifico = URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().appending(path: "third_party/fonts/pacifico/Pacifico-Regular.ttf")

    @Test func listsTheBundledFonts() throws {
        let bundled = Generators.fonts.filter(\.isBundled)
        #expect(bundled.count == 19)
        #expect(Set(bundled.map(\.id)).count == 19)
        let fredoka = try #require(bundled.first { $0.id == "fredoka-bold" })
        #expect(fredoka.group == .rounded && fredoka.name == "Fredoka Bold" && fredoka.license == "OFL-1.1")
        #expect(!fredoka.joinsLetters && !fredoka.needsBigSizes)
        let pacifico = try #require(bundled.first { $0.id == "pacifico" })
        #expect(pacifico.joinsLetters && pacifico.group == .script)
        #expect(bundled.first { $0.id == "great-vibes" }?.needsBigSizes == true)
        for font in bundled {
            #expect(font.group != nil && font.license != nil, "\(font.id)")
            #expect(font.sha256.count == 64 && font.sha256.allSatisfy(\.isHexDigit), "\(font.id)")
        }
    }

    @Test func registersTheDevicesOwnFont() async throws {
        let data = try Data(contentsOf: Self.pacifico)
        let id = "device-pacifico-\(UUID().uuidString)"
        let font = try Generators.registerFont(id: id, data: data)
        #expect(font.id == id && !font.isBundled && font.group == nil && font.license == nil)
        #expect(!font.name.isEmpty)
        let bundled = try #require(Generators.fonts.first { $0.id == "pacifico" })
        #expect(font.sha256 == bundled.sha256)
        #expect(Generators.fonts.last == font)

        // A keychain in the new font builds.
        let values: GeneratorValues = ["text": "Mia", "font": .string(id)]
        #expect(await Generators.check("text-keychain", values: values).filter(\.isError).isEmpty)
        let result = try await Generators.build("text-keychain", values: values)
        let part = try #require(result.parts.first)
        #expect(part.stats.isWatertight)

        // The same id twice is refused.
        #expect(throws: GeneratorError.self) { try Generators.registerFont(id: id, data: data) }
    }

    @Test func refusesBytesThatArentAFont() {
        do {
            try Generators.registerFont(id: "device-garbage-\(UUID().uuidString)", data: Data([1, 2, 3, 4, 5]))
            Issue.record("garbage registered")
        } catch GeneratorError.invalid(let findings) {
            #expect(findings.map(\.key) == ["text.invalid_font"])
        } catch {
            Issue.record("unexpected \(error)")
        }
        do {
            try Generators.registerFont(id: "", data: Data([1, 2, 3]))
            Issue.record("an empty id registered")
        } catch GeneratorError.invalid(let findings) {
            #expect(findings.map(\.key) == ["text.bad_font_id"])
        } catch {
            Issue.record("unexpected \(error)")
        }
    }

    @Test func refusesIdsOutsideTheDeviceRange() throws {
        let data = try Data(contentsOf: Self.pacifico)
        for id in ["pacifico-\(UUID().uuidString)", "my-font", "device-" + String(repeating: "x", count: 200)] {
            do {
                try Generators.registerFont(id: id, data: data)
                Issue.record("\(id) registered")
            } catch GeneratorError.invalid(let findings) {
                #expect(findings.map(\.key) == ["text.bad_font_id"], "\(id)")
            } catch {
                Issue.record("unexpected \(error)")
            }
        }
        #expect(!Generators.fonts.contains { $0.id == "my-font" })
    }

    @Test func readsFontsFromJSON() {
        let json = """
        [{"id": "a", "name": "A", "group": "mono", "joins_letters": false, "needs_big_sizes": true,
          "bundled": true, "license": "OFL-1.1", "sha256": "00"},
         {"id": "b", "name": "B", "group": "someday", "joins_letters": false, "needs_big_sizes": false,
          "bundled": true, "license": null, "sha256": "11"},
         {"id": "c", "name": "C", "group": null, "joins_letters": true, "needs_big_sizes": false,
          "bundled": false, "license": null, "sha256": "22"}]
        """
        let fonts = GeneratorFont.fonts(fromJSON: json)
        #expect(fonts.map(\.id) == ["a", "c"])
        #expect(fonts.first == GeneratorFont(id: "a", name: "A", group: .mono, joinsLetters: false,
                                             needsBigSizes: true, isBundled: true, license: "OFL-1.1", sha256: "00"))
        #expect(GeneratorFont.fonts(fromJSON: "nope").isEmpty)
    }
}

@Suite struct GeneratorValueTests {
    static let sample: GeneratorValues = [
        "width": 40, "depth": 12.5, "label": "Screws \"M3\"\n\u{1}é", "rounded": true, "corner": nil,
        "sizes": [1, 2.5, -3], "nested": ["a": [true, false], "b": ["c": "d"]], "tiny": 1e-7, "huge": 1e20,
    ]

    @Test func roundTripThroughJSON() throws {
        let text = GeneratorValue.object(Self.sample).jsonString
        let read = try GeneratorValue(json: Data(text.utf8))
        #expect(read == .object(Self.sample))
        // Foundation reads what we write, and we read what Foundation writes.
        _ = try JSONSerialization.jsonObject(with: Data(text.utf8))
        let encoded = try JSONEncoder().encode(Self.sample)
        #expect(try JSONDecoder().decode([String: GeneratorValue].self, from: encoded) == Self.sample)
    }

    @Test func writeCompactSortedJSON() {
        #expect(GeneratorValue.object(["b": 2, "a": [1.5, true, nil, "x"]]).jsonString == #"{"a":[1.5,true,null,"x"],"b":2}"#)
        #expect(GeneratorValue.number(-0.0).jsonString == "0")
    }

    @Test func keepBooleansApartFromNumbers() throws {
        let read = try GeneratorValue(json: Data(#"{"one": 1, "yes": true, "zero": 0, "no": false}"#.utf8))
        #expect(read == ["one": 1, "yes": true, "zero": 0, "no": false])
    }

    @Test func roundTripThroughTheCore() async throws {
        let result = try await Generators.build("core-selftest", values: ["size": 24.5])
        #expect(result.values == ["size": 24.5, "repeats": 1])
        let again = try await Generators.build("core-selftest", values: result.values)
        #expect(again.values == result.values)
    }

    @Test func contextAsJSON() {
        let context = GeneratorContext(printer: .init(bed: .init(width: 220, depth: 200, height: 250), nozzle: 0.4,
                                                      fitClearance: 0.2, layerHeight: 0.2),
                                       preferences: .init(material: "PLA"))
        #expect(context.json == [
            "printer": ["bed": ["width": 220, "depth": 200, "height": 250], "nozzle": 0.4, "fit_clearance": 0.2,
                        "layer_height": 0.2],
            "preferences": ["material": "PLA"],
        ])
        #expect(GeneratorContext().json == ["printer": [:], "preferences": [:]])
    }
}

/// Builds run on Dispatch's threads, side by side, each cancelled on its own. One test at a
/// time: each fills the build queue, and the timed ones would otherwise measure the others' load.
@Suite(.serialized) struct ParallelBuilds {
    /// Enough repeats that the build runs for seconds unless it's cancelled.
    static let slow: GeneratorValues = ["repeats": 10000]

    @Test func manyBuildsCompleteTogether() async throws {
        let sizes = stride(from: 12.0, through: 40.0, by: 2.0).map { $0 }
        let results = try await withThrowingTaskGroup(of: (Double, GeneratorResult).self) { group in
            for size in sizes {
                group.addTask { (size, try await Generators.build("core-selftest", values: ["size": .number(size)])) }
            }
            return try await group.reduce(into: [Double: GeneratorResult]()) { $0[$1.0] = $1.1 }
        }
        #expect(results.count == sizes.count)
        for (size, result) in results {
            let part = try #require(result.parts.first)
            #expect(part.stats.isWatertight)
            #expect(abs((part.stats.bounds?.max.x ?? 0) - Float(size)) <= 0.001)
        }
    }

    @Test func cancellingOneBuildLeavesTheOthers() async throws {
        let slow = Task { try await Generators.build("core-selftest", values: Self.slow) }
        let others = (0..<6).map { i in
            Task { try await Generators.build("core-selftest", values: ["size": .number(20 + Double(i))]) }
        }
        try await Task.sleep(for: .milliseconds(50))
        let cancelled = ContinuousClock.now
        slow.cancel()
        await #expect(throws: CancellationError.self) { try await slow.value }
        #expect(ContinuousClock.now - cancelled < .seconds(2))
        for task in others {
            #expect(try await task.value.parts.first?.stats.isWatertight == true)
        }
    }

    @Test func aBuildWaitingItsTurnThrowsAtOnceWhenCancelled() async throws {
        let count = Generators.maxConcurrentBuilds
        let busy = (0..<count).map { _ in Task { try await Generators.build("core-selftest", values: Self.slow) } }
        try await Task.sleep(for: .milliseconds(100))
        let waiting = Task { try await Generators.build("core-selftest", values: Self.slow) }
        try await Task.sleep(for: .milliseconds(50))
        let cancelled = ContinuousClock.now
        waiting.cancel()
        await #expect(throws: CancellationError.self) { try await waiting.value }
        #expect(ContinuousClock.now - cancelled < .seconds(1))
        for task in busy { task.cancel() }
        for task in busy {
            await #expect(throws: CancellationError.self) { try await task.value }
        }
    }

    @Test func longBuildsLeaveSwiftConcurrencysThreadsFree() async throws {
        // As many running builds as the queue allows, plus a few waiting their turn: the running
        // ones show Swift concurrency's threads stay free, the waiting ones that the queue holds
        // them back rather than parking a thread each.
        let count = Generators.maxConcurrentBuilds + 3
        let slow = (0..<count).map { _ in Task { try await Generators.build("core-selftest", values: Self.slow) } }
        try await Task.sleep(for: .milliseconds(100))
        let start = ContinuousClock.now
        // At the builds' own priority, so it measures a blocked pool, not a lower-priority
        // task losing the CPU to them.
        let quick = await Task.detached(priority: .userInitiated) { 42 }.value
        let probe = ContinuousClock.now - start
        print("probe answered in \(probe)")
        #expect(quick == 42)
        #expect(probe < .seconds(1))
        for task in slow { task.cancel() }
        for task in slow {
            await #expect(throws: CancellationError.self) { try await task.value }
        }
    }
}
