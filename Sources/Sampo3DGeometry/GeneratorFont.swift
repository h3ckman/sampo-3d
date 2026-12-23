// SPDX-License-Identifier: MPL-2.0
import Foundation

/// A font the text generators can draw: one of the bundled fonts, or one the app registered
/// with ``Generators/registerFont(id:data:)``. A text generator's `font` setting names its
/// ``id``.
public struct GeneratorFont: Hashable, Sendable, Identifiable, Codable {
    /// Where a bundled font sits in the font picker.
    public enum Group: String, Hashable, Sendable, Codable, CaseIterable {
        /// Heavy sans serifs, such as Inter Black.
        case bold
        /// Soft, rounded letters, such as Fredoka.
        case rounded
        /// Handwriting whose letters may join, such as Pacifico.
        case script
        /// Slab serifs, such as Roboto Slab.
        case slab
        /// Letters cut into islands for stencils, such as Allerta Stencil.
        case stencil
        /// Decorative display faces, such as Bungee.
        case display
        /// Monospaced letters, such as JetBrains Mono.
        case mono
        /// Faces made to be easy to read, such as Atkinson Hyperlegible.
        case legible
    }

    /// The id generators and saved models name it by, such as `pacifico` or `inter-black`.
    public var id: String
    /// The name to show, such as "Inter Black": for a registered font, the font's own full name.
    public var name: String
    /// The picker group of a bundled font; `nil` for a registered one.
    public var group: Group?
    /// A script whose letters join, so a word prints as one piece.
    public var joinsLetters: Bool
    /// Strokes so thin it needs big sizes (or thickening) to print.
    public var needsBigSizes: Bool
    /// Compiled into the core, rather than registered by the app.
    public var isBundled: Bool
    /// The SPDX id of a bundled font's license, such as `OFL-1.1`; `nil` for a registered one.
    public var license: String?
    /// SHA-256 of the font file, lower-case hex: a saved model records it with the id.
    public var sha256: String

    /// A font's description.
    public init(id: String, name: String, group: Group?, joinsLetters: Bool, needsBigSizes: Bool,
                isBundled: Bool, license: String?, sha256: String) {
        self.id = id
        self.name = name
        self.group = group
        self.joinsLetters = joinsLetters
        self.needsBigSizes = needsBigSizes
        self.isBundled = isBundled
        self.license = license
        self.sha256 = sha256
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, group, license, sha256
        case joinsLetters = "joins_letters"
        case needsBigSizes = "needs_big_sizes"
        case isBundled = "bundled"
    }
}

extension GeneratorFont {
    /// Reads the core's JSON array of fonts, in picker order.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` naming what doesn't decode: the list, or a font
    ///   by its id and index. The core and these types ship together, so a font this version
    ///   can't read is a bug, never a newer core's.
    static func fonts(fromJSON json: String) throws -> [GeneratorFont] {
        let decoder = JSONDecoder()
        return try Generators.entries("font", fromJSON: json) { try decoder.decode(GeneratorFont.self, from: $0) }
    }
}
