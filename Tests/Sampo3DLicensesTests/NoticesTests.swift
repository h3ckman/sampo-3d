// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
@testable import Sampo3DLicenses

/// The rows of `third-party.json` this suite compares the package's notices with.
struct ThirdPartyList: Decodable {
    struct Row: Decodable {
        let id, name, version, license, use: String
        let source: URL
    }
    let components: [Row]

    static func shipped() throws -> [Row] {
        let list = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("third-party.json")
        return try JSONDecoder().decode(ThirdPartyList.self, from: Data(contentsOf: list))
            .components.filter { $0.use == "shipped" }
    }
}

@Suite("Third-party notices")
struct NoticesTests {
    @Test("Every shipped row has a notice, and every notice a row")
    func noticesMatchTheList() throws {
        let rows = Set(try ThirdPartyList.shipped().map(\.id))
        let ids = try Sampo3DLicenses.notices().map(\.id)
        #expect(!rows.isEmpty)
        #expect(rows.subtracting(ids).sorted() == [], "shipped rows with no notice")
        #expect(Set(ids).subtracting(rows).sorted() == [], "notices with no shipped row")
        #expect(ids.count == Set(ids).count, "an id has two notices")
    }

    @Test("A notice says what its row says")
    func noticesRepeatTheirRow() throws {
        let notices = Dictionary(try Sampo3DLicenses.notices().map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        for row in try ThirdPartyList.shipped() {
            let notice = try #require(notices[row.id], "\(row.id) has no notice")
            #expect(notice.name == row.name)
            #expect(notice.version == row.version)
            #expect(notice.license == row.license)
            #expect(notice.source == row.source)
        }
    }

    @Test("Every notice has a text")
    func textsAreThere() throws {
        let notices = try Sampo3DLicenses.notices()
        #expect(!notices.isEmpty)
        for notice in notices {
            #expect(notice.text.contains { $0.isLetter }, "\(notice.id) has an empty text")
        }
    }

    @Test("Rust's standard library brings the notices of what it's built from")
    func standardLibrary() throws {
        let notice = try #require(try Sampo3DLicenses.notices().first { $0.id == "rust-std" })
        // The library itself, its math (from musl), its Unicode tables, and two crates it's built with
        // (memchr and hashbrown), whose holders the toolchain's own list doesn't name.
        for holder in ["The Rust Project Developers", "Rich Felker", "Unicode, Inc", "Andrew Gallant", "Amanieu d'Antras"] {
            #expect(notice.text.contains(holder), "no notice for \(holder)")
        }
    }

    @Test("A crate's own notice for code it took comes with its license")
    func ownNotices() throws {
        // dashu-int's NOTICE.md is for the ibig code in it; dashu's own license is another file.
        let notice = try #require(try Sampo3DLicenses.notices().first { $0.name == "dashu-int" })
        #expect(notice.text.contains("Tomek Czajka"))
        #expect(notice.text.contains("Jacob Zhong"))
        // minimal-lexical's LICENSE.md holds the BSD license of Go's code in it, which its SPDX line doesn't name.
        let lexical = try #require(try Sampo3DLicenses.notices().first { $0.name == "minimal-lexical" })
        #expect(lexical.text.contains("Neither the name of"))
        #expect(lexical.text.contains("Permission is hereby granted"))
    }

    @Test("Notices that only a crate's source files carry come with its license", arguments: ["libm", "rust-std"])
    func sourceNotices(name: String) throws {
        // The crate's license file names David Schultz and Sun Microsystems without their terms.
        let absent = try missing(from: name, [
            "Copyright (c) 2005 David Schultz <das@FreeBSD.ORG> All rights reserved.",
            "Redistributions in binary form must reproduce the above copyright notice",
            "ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES",
            sunsNotice,
            "Alexei Sibidanov",
        ])
        #expect(absent == [])
    }

    @Test("Sun's notice for the trigonometry in manifold-rust comes with its license")
    func manifoldSourceNotice() throws {
        let absent = try missing(from: "manifold-rust", [sunsNotice])
        #expect(absent == [])
    }

    /// The grant every one of Sun Microsystems' notices ends in.
    private let sunsNotice = "Permission to use, copy, modify, and distribute this software is freely granted, "
        + "provided that this notice is preserved."

    /// The phrases a notice, by its row's name or id, doesn't hold, however its lines break.
    private func missing(from name: String, _ phrases: [String]) throws -> [String] {
        let notice = try #require(try Sampo3DLicenses.notices().first { $0.name == name || $0.id == name })
        let text = notice.text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return phrases.filter { !text.contains($0) }
    }

    @Test("The file keeps each text once, and none that no notice uses")
    func textsAreStoredOnce() throws {
        let url = try #require(Sampo3DLicenses.file)
        let file = try JSONDecoder().decode(NoticesFile.self, from: Data(contentsOf: url))
        #expect(Set(file.texts.values).count == file.texts.count)
        #expect(Set(file.notices.flatMap(\.parts).map(\.text)) == Set(file.texts.keys))
    }

    @Test("Several texts each go under their title, one alone goes as it is")
    func joinedTexts() throws {
        let notices = try Sampo3DLicenses.notices(from: file(texts: #"{"a": "First", "b": "Second"}"#, parts: """
            [{"title": "LICENSE", "text": "a", "from": "package"}, {"title": "NOTICE", "text": "b", "from": "package"}]
            """))
        #expect(notices.map(\.text) == ["LICENSE\n\nFirst\n\n\nNOTICE\n\nSecond"])
        let one = try Sampo3DLicenses.notices(from: file(
            texts: #"{"a": "First"}"#, parts: #"[{"title": "LICENSE", "text": "a", "from": "package"}]"#))
        #expect(one.map(\.text) == ["First"])
    }

    @Test("A file with a text missing or empty, or of a later version, is refused")
    func badFiles() {
        let part = #"[{"title": "LICENSE", "text": "a", "from": "package"}]"#
        for texts in ["{}", #"{"a": ""}"#] {
            #expect(throws: NoticesError.missingText(notice: "crate:x@1.0.0", part: "LICENSE")) {
                try Sampo3DLicenses.notices(from: file(texts: texts, parts: part))
            }
        }
        #expect(throws: NoticesError.missingText(notice: "crate:x@1.0.0", part: "any")) {
            try Sampo3DLicenses.notices(from: file(texts: "{}", parts: "[]"))
        }
        #expect(throws: NoticesError.unknownVersion(2)) {
            try Sampo3DLicenses.notices(from: Data(#"{"version": 2}"#.utf8))
        }
    }

    /// A notices file with one notice.
    private func file(texts: String, parts: String) -> Data {
        Data("""
            {"version": 1, "texts": \(texts), "notices": [{"id": "crate:x@1.0.0", "name": "x", "version": "1.0.0",
             "license": "MIT", "source": "https://crates.io/crates/x/1.0.0", "parts": \(parts)}]}
            """.utf8)
    }
}
