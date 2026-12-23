// SPDX-License-Identifier: MPL-2.0
import Foundation
import Sampo3DFormats
import Sampo3DGeneratorsRust

/// Why a model was scaled: the dimension it was matched to.
public struct ScaleReference: Hashable, Sendable, Codable {
    /// The bounding-box extent that was matched.
    public var axis: MeshAxis
    /// The length it was matched to, in millimeters.
    public var targetMM: Double
    /// The capture's dimension, when the length came from one.
    public var dimension: UUID?
    /// That reading's source (`typed`, `lidar`, …), as the capture names it.
    public var source: String?

    public init(axis: MeshAxis, targetMM: Double, dimension: UUID? = nil, source: String? = nil) {
        self.axis = axis
        self.targetMM = targetMM
        self.dimension = dimension
        self.source = source
    }
}

/// One step from a scan to a printable mesh, as a ``MeshRecipe`` records it.
public enum MeshOperation: Hashable, Sendable {
    /// From the source's units and up axis to millimeters, Z up.
    case convertUnits(SourceUnits)
    /// Weld, clean, orient and close (`ViewportMesh.repaired(_:)`).
    case repair(RepairOptions)
    /// Collapse edges down to about this many triangles (`ViewportMesh.decimated(to:)`).
    case decimate(targetTriangles: Int)
    /// Cut away what's below the plane and cap it flat; `suggested` records that the plane was
    /// the core's suggestion, kept by the person.
    case planeCut(MeshPlane, suggested: Bool)
    /// Grow or shrink evenly; `reference` says what it was matched to.
    case scale(factor: Double, reference: ScaleReference?)
    /// Stand it on Z = 0, centered on the origin.
    case centerOnBed

    /// The step's name as the file writes it (`op`).
    public var name: String {
        switch self {
        case .convertUnits: "convertUnits"
        case .repair: "repair"
        case .decimate: "decimate"
        case .planeCut: "planeCut"
        case .scale: "scale"
        case .centerOnBed: "centerOnBed"
        }
    }
}

extension MeshOperation: Codable {
    private enum Keys: String, CodingKey {
        case op, units, options, targetTriangles, plane, suggested, factor, reference
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        switch try c.decode(String.self, forKey: .op) {
        case "convertUnits": self = .convertUnits(try c.decode(SourceUnits.self, forKey: .units))
        case "repair": self = .repair(try c.decode(RepairOptions.self, forKey: .options))
        case "decimate": self = .decimate(targetTriangles: try c.decode(Int.self, forKey: .targetTriangles))
        case "planeCut":
            self = .planeCut(try c.decode(MeshPlane.self, forKey: .plane),
                             suggested: try c.decodeIfPresent(Bool.self, forKey: .suggested) ?? false)
        case "scale":
            self = .scale(factor: try c.decode(Double.self, forKey: .factor),
                          reference: try c.decodeIfPresent(ScaleReference.self, forKey: .reference))
        case "centerOnBed": self = .centerOnBed
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .op, in: c, debugDescription: "Unknown mesh operation “\(other)”.")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        try c.encode(name, forKey: .op)
        switch self {
        case .convertUnits(let units): try c.encode(units, forKey: .units)
        case .repair(let options): try c.encode(options, forKey: .options)
        case .decimate(let target): try c.encode(target, forKey: .targetTriangles)
        case .planeCut(let plane, let suggested):
            try c.encode(plane, forKey: .plane)
            try c.encode(suggested, forKey: .suggested)
        case .scale(let factor, let reference):
            try c.encode(factor, forKey: .factor)
            try c.encodeIfPresent(reference, forKey: .reference)
        case .centerOnBed: break
        }
    }
}

/// How a printable model was made from a scan: the source file and every step, in order.
/// Saved beside the model as `<name>.recipe.json` (forge-ios `spec/mesh-recipe.schema.json`,
/// format 1), so the model can be rebuilt from the scan with a step changed, and anyone can see
/// what was done to it. The core replays the steps (``apply(to:)``); the source, outputs and
/// provenance are the app's.
///
/// Dates are ISO 8601: use ``init(json:)`` and ``json()``, or a coder with `.iso8601` dates.
public struct MeshRecipe: Hashable, Sendable, Codable {
    /// The format this core reads and writes.
    public static let currentFormat = 1
    public static let fileExtension = "recipe.json"

    /// The scan the steps start from.
    public struct Source: Hashable, Sendable, Codable {
        /// The source model's path relative to the project, such as `captures/2026-12-10T1532/model.usdz`.
        public var file: String
        /// How it was made: `objectCapture` (guided), `photos` (taken or imported), `mixed`.
        public var capture: String
        /// The reconstruction detail (`reduced`, `medium`, `full`, `raw`).
        public var detail: String
        /// Where it was reconstructed: `device` or `mac`.
        public var reconstructedOn: String

        public init(file: String, capture: String, detail: String, reconstructedOn: String) {
            self.file = file
            self.capture = capture
            self.detail = detail
            self.reconstructedOn = reconstructedOn
        }
    }

    /// Where the model came from and how it was made.
    public struct Provenance: Hashable, Sendable, Codable {
        public var title: String
        /// The app and its version.
        public var application: String
        public var created: Date
        /// One line on the source: "Object Capture scan, reconstructed on this iPhone (reduced detail)".
        public var source: String

        public init(title: String, application: String, created: Date = .now, source: String) {
            self.title = title
            self.application = application
            self.created = created
            self.source = source
        }
    }

    public var format: Int
    public var source: Source
    public var operations: [MeshOperation]
    /// The files written, relative to the project.
    public var outputs: [String]
    public var provenance: Provenance

    public init(source: Source, operations: [MeshOperation], outputs: [String] = [], provenance: Provenance) {
        self.format = Self.currentFormat
        self.source = source
        self.operations = operations
        self.outputs = outputs
        self.provenance = provenance
    }

    /// A recipe from its file's bytes.
    public init(json data: Data) throws {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        self = try decoder.decode(MeshRecipe.self, from: data)
    }

    /// The file's bytes: sorted keys, pretty-printed, ISO 8601 dates.
    public func json() throws -> Data {
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        return try encoder.encode(self)
    }

    /// Runs every step on the source mesh in the core: `Double` from the first step to the last,
    /// rounded to `Float` once. Runs off the main actor; cancelling the task stops it.
    ///
    /// `source` must hold ``Source/file``'s own numbers, since the recipe's `convertUnits` step
    /// converts them: read it with `ViewportReadOptions.unconverted`.
    ///
    /// ```swift
    /// let scan = try ViewportMesh(contentsOf: project.appending(path: recipe.source.file),
    ///                             options: .unconverted)
    /// let model = try await recipe.apply(to: scan)
    /// ```
    /// - Throws: ``MeshToolError/badRecipe(_:)`` for a newer format or a step whose values make
    ///   no mesh (a scale that isn't a finite number above 0 among them),
    ///   ``MeshToolError/badMesh(_:)``, or `CancellationError`.
    public func apply(to source: ViewportMesh) async throws -> ViewportMesh {
        let data: Data
        do {
            data = try json()
        } catch let error as EncodingError {
            // JSON holds no NaN or infinity, so a step with one can't be written, nor replayed.
            throw MeshToolError.badRecipe("a step holds a number JSON can't: \(error)")
        }
        let text = String(decoding: data, as: UTF8.self)
        let mesh = source.tool
        let out = try await Generators.runOnBuildQueue { cancel in
            try MeshTools.call { try recipeApply(recipeJson: text, source: mesh, cancel: cancel) }
        }
        return try source.like(out, from: "recipe")
    }
}
