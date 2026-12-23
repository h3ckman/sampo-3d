// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
import Sampo3DFormats
@testable import Sampo3DGeometry

/// The preview through Swift (h3ckman/sampo-3d#84): Name Keychain draws its pieces separately
/// with the build's findings and size; a generator without a preview draws its exact build.
@Suite struct GeneratorPreviews {
    @Test func aKeychainPreviewsSeparatelyWithTheBuildsSizeAndFindings() async throws {
        let context = GeneratorContext(printer: .init(bed: .init(width: 20, depth: 20, height: 20)))
        let values: GeneratorValues = ["text": "Mia", "font": "pacifico"]
        let preview = try await Generators.preview("text-keychain", values: values, context: context)
        let built = try await Generators.build("text-keychain", values: values, context: context)
        guard case .separate(let parts) = preview.content else {
            Issue.record("not a separate preview: \(preview.content)")
            return
        }
        #expect(parts.map(\.id) == ["keychain"])
        #expect(parts.first?.mesh.parts.first?.name == "keychain")
        #expect(preview.findings == built.findings)
        #expect(preview.findings.map(\.key).contains("parts.larger_than_bed"))
        #expect(preview.values == built.values)
        let drawn = try #require(preview.bounds)
        let exact = try #require(built.parts.first?.stats.bounds)
        for axis in 0..<3 {
            #expect(abs(drawn.min[axis] - exact.min[axis]) <= 0.001)
            #expect(abs(drawn.max[axis] - exact.max[axis]) <= 0.001)
        }
        #expect(preview.mesh.parts.count == 1)
    }

    @Test func aGeneratorWithoutAPreviewDrawsItsExactBuild() async throws {
        let preview = try await Generators.preview("core-selftest", values: ["size": 30])
        let built = try await Generators.build("core-selftest", values: ["size": 30])
        #expect(preview.content == .exact(built))
        #expect(preview.findings == built.findings)
        #expect(preview.bounds == built.parts.first?.stats.bounds)
        #expect(preview.mesh == built.mesh)
    }

    @Test func aPreviewFailsAsABuildDoes() async {
        await #expect(throws: GeneratorError.unknownGenerator("nope")) { try await Generators.preview("nope") }
        await #expect(throws: GeneratorError.self) {
            try await Generators.preview("text-keychain", values: ["font": "no-such-font"])
        }
        let task = Task {
            withUnsafeCurrentTask { $0?.cancel() }
            return try await Generators.preview("text-keychain")
        }
        await #expect(throws: CancellationError.self) { try await task.value }
    }
}
