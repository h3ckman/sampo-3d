// SPDX-License-Identifier: MPL-2.0
import Foundation
import Sampo3DFormats
import Sampo3DGeneratorsRust

/// Edge counts and pieces: what a slicer needs to know about a surface.
public struct MeshHealth: Hashable, Sendable, Codable {
    /// Edges used by one triangle only: the rims of holes.
    public var boundaryEdges: Int
    /// Edges used by three or more triangles.
    public var nonManifoldEdges: Int
    /// Edges whose two triangles run the same way (one of them is inside out).
    public var misorientedEdges: Int
    /// Groups of triangles joined through shared edges.
    public var components: Int

    public init(boundaryEdges: Int, nonManifoldEdges: Int, misorientedEdges: Int, components: Int) {
        self.boundaryEdges = boundaryEdges
        self.nonManifoldEdges = nonManifoldEdges
        self.misorientedEdges = misorientedEdges
        self.components = components
    }

    /// Closed, manifold and consistently oriented: a solid a slicer can fill.
    public var isWatertight: Bool { boundaryEdges == 0 && nonManifoldEdges == 0 && misorientedEdges == 0 }
}

/// How hard to repair. The defaults suit a photogrammetry scan in millimeters.
public struct RepairOptions: Hashable, Sendable, Codable {
    /// Corners closer than this, in millimeters, become one vertex. Scans split vertices along
    /// texture seams; welding them makes the surface one piece.
    public var weldTolerance: Double
    /// Pieces with fewer triangles than this share of the largest piece's are dropped (floating
    /// specks of background). 0 keeps everything.
    public var minimumComponentShare: Double
    /// Fill every hole, so the mesh closes.
    public var fillHoles: Bool

    public init(weldTolerance: Double = 0.001, minimumComponentShare: Double = 0.01, fillHoles: Bool = true) {
        self.weldTolerance = weldTolerance
        self.minimumComponentShare = minimumComponentShare
        self.fillHoles = fillHoles
    }
}

/// What a repair changed.
public struct RepairReport: Hashable, Sendable {
    public var weldedVertices: Int
    /// Degenerate and repeated triangles, and third triangles on an edge.
    public var removedFaces: Int
    /// Specks dropped.
    public var removedComponents: Int
    /// Triangles turned to agree with their neighbors.
    public var flippedFaces: Int
    public var filledHoles: Int
    /// Triangles added to close the holes.
    public var addedFaces: Int
    /// The repaired mesh's health.
    public var health: MeshHealth
}

/// A plane through `point`; `normal` (unit length) points to the side a cut keeps. Millimeters,
/// Z up. Codable as the recipe writes it: `{"point": [x, y, z], "normal": [x, y, z]}`.
public struct MeshPlane: Hashable, Sendable, Codable {
    public private(set) var point: SIMD3<Double>
    public private(set) var normal: SIMD3<Double>

    /// The plane through `point` facing `normal`, made unit length; nil for a zero normal or a
    /// number that isn't finite.
    public init?(point: SIMD3<Double>, normal: SIMD3<Double>) {
        let length = (normal * normal).sum().squareRoot()
        let unit = normal / length
        guard length > 0, (0..<3).allSatisfy({ point[$0].isFinite && unit[$0].isFinite }) else { return nil }
        self.point = point
        self.normal = unit
    }

    /// The horizontal plane at height `z`, keeping what's above.
    public static func horizontal(z: Double) -> MeshPlane {
        MeshPlane(unchecked: SIMD3(0, 0, z), normal: SIMD3(0, 0, 1))
    }

    private init(unchecked point: SIMD3<Double>, normal: SIMD3<Double>) {
        self.point = point
        self.normal = normal
    }

    private enum CodingKeys: String, CodingKey { case point, normal }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let point = try c.decode([Double].self, forKey: .point)
        let normal = try c.decode([Double].self, forKey: .normal)
        guard point.count == 3, normal.count == 3,
              let plane = MeshPlane(point: SIMD3(point[0], point[1], point[2]),
                                    normal: SIMD3(normal[0], normal[1], normal[2])) else {
            throw DecodingError.dataCorruptedError(forKey: .normal, in: c, debugDescription:
                "A plane needs three finite numbers for its point and a normal that isn't zero.")
        }
        self = plane
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode([point.x, point.y, point.z], forKey: .point)
        try c.encode([normal.x, normal.y, normal.z], forKey: .normal)
    }

    var tool: ToolPlane { ToolPlane(point: [point.x, point.y, point.z], normal: [normal.x, normal.y, normal.z]) }

    init(_ plane: ToolPlane) throws {
        guard plane.point.count == 3, plane.normal.count == 3,
              let made = MeshPlane(point: SIMD3(plane.point[0], plane.point[1], plane.point[2]),
                                   normal: SIMD3(plane.normal[0], plane.normal[1], plane.normal[2])) else {
            throw MeshToolError.panicked("the core returned a plane that isn't one")
        }
        self = made
    }
}

/// What a plane cut did.
public struct CutReport: Hashable, Sendable {
    /// Closed loops where the plane met the surface, each capped flat.
    public var cappedLoops: Int
    /// 1 when some of the rim didn't close (the surface had a hole at the plane), else 0; a
    /// repair afterwards closes it.
    public var openLoops: Int
    /// The caps' area, in square millimeters.
    public var capArea: Double
}

/// An extent of a mesh's bounding box.
public enum MeshAxis: String, Hashable, Sendable, Codable, CaseIterable {
    /// Width, left to right.
    case x
    /// Depth, front to back.
    case y
    /// Height.
    case z
}

/// Where a mesh's numbers came from: the length of one unit in meters and the up axis, as the
/// file states them (USD's `metersPerUnit` and `upAxis`).
public struct SourceUnits: Hashable, Sendable, Codable {
    /// The axis a source file calls up.
    public enum UpAxis: String, Hashable, Sendable, Codable {
        case y = "Y"
        case z = "Z"
    }

    public var metersPerUnit: Double
    public var upAxis: UpAxis

    public init(metersPerUnit: Double, upAxis: UpAxis) {
        self.metersPerUnit = metersPerUnit
        self.upAxis = upAxis
    }

    /// USD's own fallbacks when a stage doesn't say: centimeters, Y up.
    public static let usdFallback = SourceUnits(metersPerUnit: 0.01, upAxis: .y)
    /// What Object Capture and `PhotogrammetrySession` write: meters, Y up.
    public static let objectCapture = SourceUnits(metersPerUnit: 1, upAxis: .y)

    /// Millimeters per source unit.
    public var millimetersPerUnit: Double { metersPerUnit * 1000 }
}

/// Why a mesh tool made nothing. Cancelling the calling task throws `CancellationError`.
public enum MeshToolError: Error, Hashable, Sendable {
    /// The mesh's indices don't make triangles of its positions.
    case badMesh(String)
    /// A value the tool can't use, such as a scale of 0.
    case badValue(String)
    /// The recipe isn't one this core can replay: unknown steps, or a newer format.
    case badRecipe(String)
    /// A bug in the core, never in the mesh: the core panicked, or it returned a mesh or a plane
    /// that isn't one (the reason names it).
    case panicked(String)
}

/// The mesh tools in Sampo3D's geometry core, which make a scan printable: forge-ios MeshKit's,
/// run in Rust. Each works on the whole mesh, every part together, and returns one part. They
/// compute in `Double` inside and round to `Float` once.
extension ViewportMesh {
    /// Edge counts and pieces: whether a slicer can fill it.
    public var health: MeshHealth {
        get throws {
            try MeshTools.call { try MeshTools.health(meshHealth(mesh: tool)) }
        }
    }

    /// Welded, cleaned (degenerate and repeated triangles, a third triangle on an edge,
    /// specks), oriented outward and closed. Watertight when the holes are simple loops, which
    /// is what photogrammetry leaves. Runs off the main actor; cancelling the task stops it.
    public func repaired(_ options: RepairOptions = RepairOptions()) async throws -> (mesh: ViewportMesh, report: RepairReport) {
        let mesh = tool
        let ffi = ToolRepairOptions(weldTolerance: options.weldTolerance,
                                    minimumComponentShare: options.minimumComponentShare,
                                    fillHoles: options.fillHoles)
        let repaired = try await Generators.runOnBuildQueue { cancel in
            try MeshTools.call { try meshRepair(mesh: mesh, options: ffi, cancel: cancel) }
        }
        let r = repaired.report
        let report = RepairReport(weldedVertices: Int(clamping: r.weldedVertices), removedFaces: Int(clamping: r.removedFaces),
                                  removedComponents: Int(clamping: r.removedComponents),
                                  flippedFaces: Int(clamping: r.flippedFaces), filledHoles: Int(clamping: r.filledHoles),
                                  addedFaces: Int(clamping: r.addedFaces), health: MeshTools.health(r.health))
        return (try like(repaired.mesh, from: "repair"), report)
    }

    /// The part on the normal's side of `plane`, the cut closed with flat caps, so a watertight
    /// mesh stays watertight and gains a flat base. Triangles lying in the plane are replaced by
    /// the cap. Capping a long rim is slow, so decimate a big scan first; runs off the main
    /// actor, and cancelling the task stops it.
    public func cut(by plane: MeshPlane) async throws -> (mesh: ViewportMesh, report: CutReport) {
        let mesh = tool
        let ffiPlane = plane.tool
        let cut = try await Generators.runOnBuildQueue { cancel in
            try MeshTools.call { try meshCut(mesh: mesh, plane: ffiPlane, cancel: cancel) }
        }
        let report = CutReport(cappedLoops: Int(clamping: cut.report.cappedLoops),
                               openLoops: Int(clamping: cut.report.openLoops), capArea: cut.report.capArea)
        return (try like(cut.mesh, from: "cut"), report)
    }

    /// Where to cut for a flat base when the person hasn't said: the lowest flat region (a
    /// scan's ragged rim or patch of tabletop), `clearance` above its top; with none, a cut
    /// `fallbackShare` of the height above the bottom. Runs off the main actor.
    public func suggestedBase(clearance: Double = 0.2, fallbackShare: Double = 0.01) async throws -> MeshPlane {
        let mesh = tool
        let plane = try await Generators.runOnBuildQueue { _ in
            try MeshTools.call { try meshSuggestedBase(mesh: mesh, clearance: clearance, fallbackShare: fallbackShare) }
        }
        return try MeshPlane(plane)
    }

    /// Fewer triangles with the shape kept, down to about `targetTriangles`: quadric-error edge
    /// collapses that never pinch the surface or turn a triangle over, so a watertight mesh
    /// stays watertight. Under the target, the mesh comes back as it is. Runs off the main
    /// actor; cancelling the task stops it.
    public func decimated(to targetTriangles: Int) async throws -> ViewportMesh {
        let mesh = tool
        let target = UInt64(max(targetTriangles, 0))
        let out = try await Generators.runOnBuildQueue { cancel in
            try MeshTools.call { try meshDecimate(mesh: mesh, targetTriangles: target, cancel: cancel) }
        }
        return try like(out, from: "decimation")
    }

    /// Grown or shrunk by `factor` on every axis, about the center of its footprint at its base,
    /// so it stays where it stands. A factor that isn't a finite number above 0 throws.
    public func scaled(by factor: Double) throws -> ViewportMesh {
        try like(MeshTools.call { try meshScale(mesh: tool, factor: factor) }, from: "scaling")
    }

    /// The uniform factor that makes the bounding box `targetMM` long along `axis`; nil when the
    /// mesh has no extent there or the target isn't a finite number above 0.
    public func scaleFactor(toMatch targetMM: Double, along axis: MeshAxis) throws -> Double? {
        let ffi: ToolAxis = switch axis {
        case .x: .x
        case .y: .y
        case .z: .z
        }
        return try MeshTools.call { try meshScaleFactor(mesh: tool, targetMm: targetMM, axis: ffi) }
    }

    /// The mesh in millimeters, Z up, from a source in `units`: a Y-up source turns a quarter
    /// about X, so its up becomes +Z and its front −Y.
    ///
    /// This mesh must hold the source's own numbers: read the file with
    /// `ViewportReadOptions.unconverted`. A mesh read with the default options is already in
    /// millimeters, Z up, and converting it again makes it 1000 times too big and turned twice.
    public func converted(from units: SourceUnits) throws -> ViewportMesh {
        let up: ToolUpAxis = units.upAxis == .y ? .y : .z
        return try like(MeshTools.call {
            try meshConvertUnits(mesh: tool, metersPerUnit: units.metersPerUnit, upAxis: up)
        }, from: "unit conversion")
    }

    /// Moved so its footprint is centered on the origin and it rests on Z = 0.
    public func centeredOnBed() throws -> ViewportMesh {
        try like(MeshTools.call { try meshCenterOnBed(mesh: tool) }, from: "centering")
    }

    /// Every part as one mesh, its indices shifted past the parts before it.
    var tool: ToolMesh {
        let (positions, indices) = joined
        return ToolMesh(positions: positions, indices: indices)
    }

    /// A one-part mesh from the core, keeping this mesh's source unit and format; `tool` is what
    /// made it, such as `repair`.
    ///
    /// - Throws: ``MeshToolError/panicked(_:)`` naming `tool` when the mesh's floats don't fill
    ///   whole positions.
    func like(_ mesh: ToolMesh, from tool: String) throws -> ViewportMesh {
        try like(positions: mesh.positions, indices: mesh.indices, from: tool)
    }

    /// A one-part mesh from the core's position floats (three per position) and indices, keeping
    /// this mesh's source unit and format; `tool` is what made it, such as `repair`.
    ///
    /// - Throws: ``MeshToolError/panicked(_:)`` naming `tool` when the floats don't fill whole
    ///   positions.
    func like(positions flat: [Float], indices: [UInt32], from tool: String) throws -> ViewportMesh {
        guard let positions = Generators.positions(fromFlat: flat) else {
            throw MeshToolError.panicked(
                "the core's mesh from \(tool) has \(flat.count) position floats, not three per position")
        }
        return ViewportMesh(parts: [Part(positions: positions, indices: indices)], sourceUnit: sourceUnit, format: format)
    }
}

enum MeshTools {
    static func health(_ h: ToolHealth) -> MeshHealth {
        MeshHealth(boundaryEdges: Int(clamping: h.boundaryEdges), nonManifoldEdges: Int(clamping: h.nonManifoldEdges),
                   misorientedEdges: Int(clamping: h.misorientedEdges), components: Int(clamping: h.components))
    }

    /// Runs a core call, its errors as ``MeshToolError`` or `CancellationError`.
    static func call<T>(_ body: () throws -> T) throws -> T {
        do {
            return try body()
        } catch let error as Sampo3DGeneratorsRust.MeshToolError {
            switch error {
            case .BadMesh(let reason): throw Sampo3DGeometry.MeshToolError.badMesh(reason)
            case .BadValue(let reason): throw Sampo3DGeometry.MeshToolError.badValue(reason)
            case .BadRecipe(let reason): throw Sampo3DGeometry.MeshToolError.badRecipe(reason)
            case .Cancelled: throw CancellationError()
            case .Panicked(let reason): throw Sampo3DGeometry.MeshToolError.panicked(reason)
            }
        }
    }
}
