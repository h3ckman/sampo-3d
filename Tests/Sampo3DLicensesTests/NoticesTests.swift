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
        // The library itself, its math (from musl), its Unicode tables, and a crate it's built with.
        for holder in ["The Rust Project Developers", "Rich Felker", "Unicode, Inc", "Alex Crichton"] {
            #expect(notice.text.contains(holder), "no notice for \(holder)")
        }
    }

    @Test("A crate's own notice for code it took comes with its license")
    func ownNotices() throws {
        // dashu-int's NOTICE.md is for the ibig code in it; dashu's own license is another file.
        let notice = try #require(try Sampo3DLicenses.notices().first { $0.name == "dashu-int" })
        #expect(notice.text.contains("Tomek Czajka"))
        #expect(notice.text.contains("Jacob Zhong"))
    }
}
