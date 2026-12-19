// SPDX-License-Identifier: MPL-2.0
import Foundation

/// A generator's description: what it's called and where it sits, plus its whole manifest
/// (forge `spec/generator.schema.json`, format 2) for the settings form and the AI.
public struct GeneratorManifest: Hashable, Sendable, Identifiable {
    /// The stable id, such as `text-keychain`, that ``Generators/check(_:values:context:)`` and
    /// ``Generators/build(_:values:context:)`` take.
    public var id: String
    /// Rises whenever the same values would make a different part.
    public var version: Int
    /// The lowest core version that builds this version, such as `1.0`.
    public var core: String
    /// The name people see, in English, title case.
    public var title: String
    /// One plain sentence on what it makes.
    public var summary: String
    /// Where it sits in the Generators shelf, such as `storage`.
    public var category: String
    /// Words Search and the AI match against.
    public var keywords: [String]
    /// The whole manifest as JSON: its settings schema, form groups, outputs, printing advice
    /// and presets.
    public var json: Data

    /// Reads a manifest from its JSON.
    ///
    /// - Throws: `DecodingError` when `json` isn't a manifest.
    public init(json: Data) throws {
        let fields = try JSONDecoder().decode(Fields.self, from: json)
        id = fields.id
        version = fields.version
        core = fields.core
        title = fields.title
        summary = fields.summary
        category = fields.category
        keywords = fields.keywords
        self.json = json
    }

    /// The manifest as a value, to read its settings and form.
    public var value: GeneratorValue {
        (try? GeneratorValue(json: json)) ?? .null
    }

    private struct Fields: Decodable {
        var id: String
        var version: Int
        var core: String
        var title: String
        var summary: String
        var category: String
        var keywords: [String]
    }
}
