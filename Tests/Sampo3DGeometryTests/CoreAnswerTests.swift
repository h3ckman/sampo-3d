// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
@testable import Sampo3DGeometry

/// Every answer the core gives as JSON fails loudly when it doesn't decode: a
/// `GeneratorError.panicked` whose reason names what didn't decode (from a check, one
/// `generator.panicked` finding), never an empty list or map. Good JSON still decodes.
@Suite struct CoreAnswers {
    /// A manifest as the core writes one.
    static func manifest(_ id: String) -> String {
        """
        {"format": 2, "id": "\(id)", "version": 3, "core": "1.0", "title": "Spacer",
         "summary": "A round spacer.", "category": "parts", "keywords": ["spacer"],
         "settings": {"type": "object", "properties": {}}, "form": {"groups": []},
         "outputs": [{"id": "\(id)", "title": "Spacer"}]}
        """
    }

    /// A bundled font's entry as the core writes one.
    static func font(_ id: String, group: String = "mono") -> String {
        """
        {"id": "\(id)", "name": "A", "group": "\(group)", "joins_letters": false, "needs_big_sizes": true,
         "bundled": true, "license": "OFL-1.1", "sha256": "00"}
        """
    }

    /// The reason of a `.panicked` error; `nil` for any other error, or none.
    private func reason(_ error: GeneratorError?) -> String? {
        if case .panicked(let reason)? = error { reason } else { nil }
    }

    @Test func theCoresOwnListsDecode() throws {
        #expect(try Generators.coreManifests().map(\.id).contains("text-keychain"))
        #expect(try Generators.coreFonts().contains { $0.id == "pacifico" })
    }

    @Test func goodListsDecodeInOrder() throws {
        let list = "[\(Self.manifest("spacer")), \(Self.manifest("washer"))]"
        #expect(try Generators.manifests(fromJSON: list).map(\.id) == ["spacer", "washer"])
        #expect(try Generators.manifests(fromJSON: "[]").isEmpty)
        #expect(try GeneratorFont.fonts(fromJSON: "[\(Self.font("a")), \(Self.font("b"))]").map(\.id) == ["a", "b"])
    }

    @Test(arguments: [
        ("not json", "the core's manifest list didn't decode: "),
        (#"{"id": "spacer"}"#, "the core's manifest list isn't a JSON array"),
        ("[\(CoreAnswers.manifest("spacer")), 7]", "the core's manifest at index 1 isn't a JSON object"),
        (#"[\#(CoreAnswers.manifest("spacer")), {"id": "block"}]"#,
         "the core's manifest block (index 1) didn't decode: "),
        (#"[\#(CoreAnswers.manifest("spacer")), {"title": "Block"}]"#,
         "the core's manifest at index 1 didn't decode: "),
    ])
    func aManifestListThatDoesNotDecode(json: String, expected: String) {
        let error = #expect(throws: GeneratorError.self) { try Generators.manifests(fromJSON: json) }
        #expect(reason(error)?.hasPrefix(expected) == true)
    }

    @Test(arguments: [
        ("nope", "the core's font list didn't decode: "),
        ("[\(CoreAnswers.font("a")), 3]", "the core's font at index 1 isn't a JSON object"),
        // A picker group this version doesn't know: the core and these types disagree.
        ("[\(CoreAnswers.font("a")), \(CoreAnswers.font("b", group: "someday"))]",
         "the core's font b (index 1) didn't decode: "),
    ])
    func aFontListThatDoesNotDecode(json: String, expected: String) {
        let error = #expect(throws: GeneratorError.self) { try GeneratorFont.fonts(fromJSON: json) }
        #expect(reason(error)?.hasPrefix(expected) == true)
    }

    @Test(arguments: ["build", "preview"])
    func findingsAndValuesFromABuildOrAPreview(call: String) throws {
        let (findings, values) = try Generators.findingsAndValues(
            findingsJSON: #"[{"severity": "warning", "key": "parts.larger_than_bed", "arguments": {"size": [1, 2, 3]}}]"#,
            valuesJSON: #"{"height": 10}"#, from: call)
        #expect(findings == [GeneratorFinding(severity: .warning, key: "parts.larger_than_bed",
                                              arguments: ["size": [1, 2, 3]])])
        #expect(values == ["height": 10])

        let badFindings = #expect(throws: GeneratorError.self) {
            try Generators.findingsAndValues(findingsJSON: "{", valuesJSON: "{}", from: call)
        }
        #expect(reason(badFindings)?.hasPrefix("the core's findings from \(call) didn't decode: ") == true)
        let badValues = #expect(throws: GeneratorError.self) {
            try Generators.findingsAndValues(findingsJSON: "[]", valuesJSON: "[1]", from: call)
        }
        #expect(reason(badValues)?.hasPrefix("the core's values from \(call) didn't decode: ") == true)
    }

    @Test func theFindingsOfInvalidValues() {
        #expect(Generators.invalidError(findingsJSON: #"[{"severity": "error", "key": "values.missing"}]"#)
                == .invalid([GeneratorFinding(severity: .error, key: "values.missing")]))
        let error = Generators.invalidError(findingsJSON: #"[{"severity": "fatal", "key": "values.missing"}]"#)
        #expect(reason(error)?.hasPrefix("the core's findings for invalid values didn't decode: ") == true)
    }

    @Test func theFindingOfFailedGeometry() {
        #expect(Generators.failedError(findingJSON: #"{"severity": "error", "key": "geometry.failed"}"#)
                == .failed(GeneratorFinding(severity: .error, key: "geometry.failed")))
        let error = Generators.failedError(findingJSON: "not json")
        #expect(reason(error)?.hasPrefix("the core's finding for failed geometry didn't decode: ") == true)
        #expect(error.errorDescription?.hasPrefix("The geometry core failed: the core's finding for failed geometry")
                == true)
    }

    @Test func theFindingsOfACheck() throws {
        #expect(Generators.checkFindings(fromJSON: #"[{"severity": "warning", "key": "text.thin"}]"#)
                == [GeneratorFinding(severity: .warning, key: "text.thin")])
        let findings = Generators.checkFindings(fromJSON: #"{"severity": "warning"}"#)
        let finding = try #require(findings.first)
        #expect(findings.count == 1)
        #expect(finding.severity == .error && finding.key == "generator.panicked")
        #expect(finding.arguments["reason"]?.string?.hasPrefix("the core's findings from check didn't decode: ") == true)
    }

    @Test func theEntryOfARegisteredFont() throws {
        let entry = """
        {"id": "device-a", "name": "A", "group": null, "joins_letters": false, "needs_big_sizes": false,
         "bundled": false, "license": null, "sha256": "00"}
        """
        #expect(try Generators.registeredFont(fromJSON: entry).id == "device-a")
        let error = #expect(throws: GeneratorError.self) {
            try Generators.registeredFont(fromJSON: #"{"id": "device-a"}"#)
        }
        #expect(reason(error)?.hasPrefix("the core's entry for the registered font didn't decode: ") == true)
    }
}

/// The records the core hands Swift as plain arrays, a box and a mesh, fail loudly when they're
/// malformed, naming what they belong to, rather than becoming no box or fewer positions.
@Suite struct CoreRecords {
    /// The reason of a `.panicked` error; `nil` for any other error, or none.
    private func reason(_ error: GeneratorError?) -> String? {
        if case .panicked(let reason)? = error { reason } else { nil }
    }

    @Test func aBoxWithoutThreeCoordinatesIsAnError() {
        let error = #expect(throws: GeneratorError.self) {
            try Generators.bounds(min: [0, 0], max: [1, 1, 1], of: "part body")
        }
        #expect(reason(error)?.hasPrefix("the core's box for part body") == true)
    }

    @Test func aMeshWithFloatsLeftOverIsAnError() {
        let error = #expect(throws: GeneratorError.self) {
            try Generators.mesh("body", flat: [0, 0, 0, 1, 1], indices: [])
        }
        #expect(reason(error)?.hasPrefix("the core's mesh for body") == true)
    }

    @Test func wellFormedRecordsStillRead() throws {
        let box = try Generators.bounds(min: [0, 0, 0], max: [1, 2, 3], of: "part body")
        #expect(box == GeneratorStats.Bounds(min: [0, 0, 0], max: [1, 2, 3]))
        let mesh = try Generators.mesh("body", flat: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2])
        #expect(mesh.parts.map(\.name) == ["body"])
        #expect(mesh.parts.first?.positions == [[0, 0, 0], [1, 0, 0], [0, 1, 0]])
        #expect(mesh.parts.first?.indices == [0, 1, 2])
    }
}
