// SPDX-License-Identifier: MPL-2.0
import Foundation
import Sampo3DFormats

/// A finished build: the parts, the check's warnings and the values it was built with.
public struct GeneratorResult: Hashable, Sendable {
    /// The parts, in the generator's order.
    public var parts: [GeneratorPart]
    /// Warnings to show beside the preview, such as `parts.larger_than_bed`; never errors.
    public var findings: [GeneratorFinding]
    /// The values filled from the context and the defaults, every setting present: what a
    /// saved run records.
    public var values: GeneratorValues

    /// A result.
    public init(parts: [GeneratorPart], findings: [GeneratorFinding] = [], values: GeneratorValues = [:]) {
        self.parts = parts
        self.findings = findings
        self.values = values
    }

    /// Every part as one mesh, a `ViewportMesh.Part` each, named by the part's id.
    public var mesh: ViewportMesh {
        ViewportMesh(parts: parts.flatMap(\.mesh.parts), format: .threeMF)
    }

    /// The part with this id, when the build made it.
    public func part(_ id: String) -> GeneratorPart? {
        parts.first { $0.id == id }
    }
}

/// One part a build made.
public struct GeneratorPart: Hashable, Sendable, Identifiable {
    /// One of the manifest's `outputs`, such as `lid`.
    public var id: String
    /// The part in millimeters, Z up: one `ViewportMesh.Part` named `id`, with shared
    /// positions and no normals. Its format is `ViewportFileFormat.threeMF`, the format a
    /// generated part is saved in.
    public var mesh: ViewportMesh
    /// The part's measures, from the core.
    public var stats: GeneratorStats

    /// A part.
    public init(id: String, mesh: ViewportMesh, stats: GeneratorStats) {
        self.id = id
        self.mesh = mesh
        self.stats = stats
    }
}

/// A part's measures, from the core.
public struct GeneratorStats: Hashable, Sendable {
    /// An axis-aligned box in millimeters.
    public struct Bounds: Hashable, Sendable {
        /// The low corner.
        public var min: SIMD3<Float>
        /// The high corner.
        public var max: SIMD3<Float>

        /// A box.
        public init(min: SIMD3<Float>, max: SIMD3<Float>) {
            self.min = min
            self.max = max
        }

        /// The box's size along each axis.
        public var size: SIMD3<Float> { max - min }
    }

    /// Cubic millimeters.
    public var volume: Double
    /// Surface area, square millimeters.
    public var area: Double
    /// The box around the part; `nil` when it has no positions.
    public var bounds: Bounds?
    /// Connected pieces.
    public var pieceCount: Int
    /// Triangles.
    public var triangleCount: Int
    /// Every edge is shared by exactly two triangles.
    public var isWatertight: Bool

    /// Measures.
    public init(volume: Double, area: Double, bounds: Bounds?, pieceCount: Int, triangleCount: Int, isWatertight: Bool) {
        self.volume = volume
        self.area = area
        self.bounds = bounds
        self.pieceCount = pieceCount
        self.triangleCount = triangleCount
        self.isWatertight = isWatertight
    }
}

/// Why a build made nothing. A cancelled build throws `CancellationError` instead.
public enum GeneratorError: Error, Hashable, Sendable, LocalizedError {
    /// The values or the generator's check found errors (all findings, warnings too).
    case invalid([GeneratorFinding])
    /// No generator has this id.
    case unknownGenerator(String)
    /// The geometry failed, with a finding to show.
    case failed(GeneratorFinding)
    /// The values or the context had no JSON form (`what` is `values` or `context`), such as a
    /// number that isn't finite.
    case notJSON(what: String, reason: String)
    /// A bug in the core or in its bridge to Swift, never in the values: the core panicked, or it
    /// answered with JSON these types can't read (the reason names what, and why).
    case panicked(String)

    /// A description for logs; the app shows findings through its own localized messages.
    public var errorDescription: String? {
        switch self {
        case .invalid(let findings): "Invalid values: \(findings.map(\.key).joined(separator: ", "))"
        case .unknownGenerator(let id): "No generator \(id)"
        case .failed(let finding): "The build failed: \(finding.key)"
        case .notJSON(let what, let reason): "Not JSON (\(what)): \(reason)"
        case .panicked(let reason): "The geometry core failed: \(reason)"
        }
    }
}
