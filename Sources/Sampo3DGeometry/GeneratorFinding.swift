// SPDX-License-Identifier: MPL-2.0
import Foundation

/// One problem with a generator's values: a localization key and its arguments, pointing at the
/// settings it's about.
///
/// Keys the core uses for every generator (arguments in brackets): `values.not_object`,
/// `values.unknown_setting`, `values.missing`, `values.wrong_type` (`expected`),
/// `values.not_an_option` (`options`), `values.below_minimum` (`minimum`), `values.above_maximum`
/// (`maximum`), `values.off_step` (`step`), `values.too_short` (`minimum`), `values.too_long`
/// (`maximum`), `values.not_json` and `context.not_json` (`reason`), `generator.unknown` (`id`),
/// `generator.panicked` (`reason`), and the warning `parts.larger_than_bed` (`size`, `bed`).
/// A geometry failure is `geometry.invalid_input` (`what`), `geometry.not_manifold` or
/// `geometry.failed` (`status`). A generator's own keys start with its id.
public struct GeneratorFinding: Hashable, Sendable, Codable {
    /// How bad a finding is.
    public enum Severity: String, Hashable, Sendable, Codable {
        /// The values can't build.
        case error
        /// The values build; the finding is shown beside the preview.
        case warning
    }

    /// Whether it stops the build.
    public var severity: Severity
    /// The localization key, such as `values.below_minimum`.
    public var key: String
    /// The message's arguments by name.
    public var arguments: [String: GeneratorValue]
    /// The ids of the settings it points at; empty for the values as a whole.
    public var settings: [String]

    /// A finding.
    public init(severity: Severity, key: String, arguments: [String: GeneratorValue] = [:], settings: [String] = []) {
        self.severity = severity
        self.key = key
        self.arguments = arguments
        self.settings = settings
    }

    /// Whether it's an error.
    public var isError: Bool { severity == .error }

    private enum CodingKeys: String, CodingKey {
        case severity, key, arguments, settings
    }

    /// Reads a finding as the core writes it; `arguments` and `settings` may be left out.
    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        severity = try container.decode(Severity.self, forKey: .severity)
        key = try container.decode(String.self, forKey: .key)
        arguments = try container.decodeIfPresent([String: GeneratorValue].self, forKey: .arguments) ?? [:]
        settings = try container.decodeIfPresent([String].self, forKey: .settings) ?? []
    }
}
