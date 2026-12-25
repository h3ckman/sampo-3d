// SPDX-License-Identifier: MPL-2.0
import Foundation

/// The third-party things this release ships, each with its license text.
///
/// ```swift
/// for notice in try Sampo3DLicenses.notices() {
///     print(notice.name, notice.version, notice.license)
///     print(notice.text)
/// }
/// ```
///
/// The texts are in the package, so an app can show them offline.
public enum Sampo3DLicenses {
    /// One third-party thing and the license text that goes with it.
    public struct Notice: Sendable, Hashable, Identifiable {
        /// The row's id in the package's `third-party.json`, such as `crate:uniffi@0.33.0`.
        public let id: String
        /// Its name, as its authors write it.
        public let name: String
        /// Its version: a release, or the commit it was taken from.
        public let version: String
        /// Its license as an SPDX expression, such as `MIT OR Apache-2.0`.
        public let license: String
        /// Where it comes from.
        public let source: URL
        /// The license text that applies, with the thing's own notice where it has one. Where the
        /// license offers a choice, it's the text of the one Sampo3D uses it under.
        public let text: String
    }

    /// Every third-party thing this release ships, in the order of the package's `third-party.json`.
    ///
    /// It reads a file of about 400 KB on each call, so keep the result rather than calling it
    /// for every row of a list.
    /// - Throws: An error when the package's notices are missing or can't be read.
    public static func notices() throws -> [Notice] {
        guard let file else { throw NoticesError.missingFile }
        return try notices(from: Data(contentsOf: file))
    }

    /// `notices.json` in the package's built resources.
    static var file: URL? { Bundle.module.url(forResource: "notices", withExtension: "json") }

    /// The notices in a file `scripts/license-texts.py` wrote.
    static func notices(from data: Data) throws -> [Notice] {
        let decoder = JSONDecoder()
        let version = try decoder.decode(NoticesFile.Version.self, from: data).version
        guard version == NoticesFile.supportedVersion else { throw NoticesError.unknownVersion(version) }
        let file = try decoder.decode(NoticesFile.self, from: data)
        return try file.notices.map { entry in
            let texts = try entry.parts.map { part in
                guard let text = file.texts[part.text], !text.isEmpty else {
                    throw NoticesError.missingText(notice: entry.id, part: part.title)
                }
                return (title: part.title, text: text)
            }
            guard let first = texts.first else { throw NoticesError.missingText(notice: entry.id, part: "any") }
            // Several texts each go under their title; one alone needs none.
            let text = texts.count == 1 ? first.text
                : texts.map { "\($0.title)\n\n\($0.text)" }.joined(separator: "\n\n\n")
            return Notice(id: entry.id, name: entry.name, version: entry.version, license: entry.license,
                          source: entry.source, text: text)
        }
    }
}

/// The package's `notices.json`, as `scripts/license-texts.py` describes it.
struct NoticesFile: Decodable {
    static let supportedVersion = 1

    struct Version: Decodable { let version: Int }

    struct Entry: Decodable {
        let id, name, version, license: String
        let source: URL
        let parts: [Part]
    }

    struct Part: Decodable {
        let title: String
        /// The text's key in ``NoticesFile/texts``.
        let text: String
    }

    /// Each distinct text once, by its id.
    let texts: [String: String]
    let notices: [Entry]
}

enum NoticesError: Error, Equatable, CustomStringConvertible {
    case missingFile
    case unknownVersion(Int)
    case missingText(notice: String, part: String)

    var description: String {
        switch self {
        case .missingFile:
            "Sampo3DLicenses has no notices.json in its resources"
        case .unknownVersion(let version):
            "notices.json is version \(version); this release reads version \(NoticesFile.supportedVersion)"
        case .missingText(let notice, let part):
            "notices.json has no text for \(notice) (\(part))"
        }
    }
}
