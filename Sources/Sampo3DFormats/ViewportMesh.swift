// SPDX-License-Identifier: MPL-2.0
import Foundation

/// A triangle mesh read from a 3D file, in millimeters with Z up, ready for any renderer.
///
/// Files are read with their units and axes made explicit: printing formats (STL, OBJ, PLY,
/// 3MF) are millimeters and Z up unless they say otherwise, glTF is meters and Y up, and USD
/// carries its own. Everything is converted on the way in.
///
/// ```swift
/// let mesh = try ViewportMesh(contentsOf: url)
/// print(mesh.triangleCount, mesh.bounds?.size ?? .zero)
/// ```
public struct ViewportMesh: Hashable, Sendable {
    /// One part of a file: an STL, an OBJ group, a mesh object of a 3MF build item (an item made of
    /// components gives one part per component's mesh, all with the same ``buildItem``), a glTF
    /// primitive.
    public struct Part: Hashable, Sendable {
        public var name: String?
        /// Vertex positions in millimeters, Z up.
        public var positions: [SIMD3<Float>]
        /// One normal per position (unit length), when the file has them.
        public var normals: [SIMD3<Float>]?
        /// One linear RGBA color per position, when the file has them.
        public var colors: [SIMD4<Float>]?
        /// Three indices into `positions` per triangle, counter-clockwise seen from outside.
        public var indices: [UInt32]
        /// The part's color (linear RGBA), from its material, when the file has one.
        public var color: SIMD4<Float>?
        /// 3MF only: the build item the part belongs to. An item made of components (the
        /// Production extension's `p:path` parts, as slicers write projects) gives several parts
        /// with the same item; ``ViewportMesh/placedItems`` puts them back together.
        public var buildItem: BuildItem?

        public init(name: String? = nil, positions: [SIMD3<Float>], normals: [SIMD3<Float>]? = nil,
                    colors: [SIMD4<Float>]? = nil, indices: [UInt32], color: SIMD4<Float>? = nil,
                    buildItem: BuildItem? = nil) {
            self.name = name
            self.positions = positions
            self.normals = normals
            self.colors = colors
            self.indices = indices
            self.color = color
            self.buildItem = buildItem
        }

        public var triangleCount: Int { indices.count / 3 }

        /// The box around the part's vertices; nil when it has none.
        public var bounds: (min: SIMD3<Float>, max: SIMD3<Float>)? {
            guard var low = positions.first else { return nil }
            var high = low
            for p in positions {
                low = pointwiseMin(low, p)
                high = pointwiseMax(high, p)
            }
            return (low, high)
        }
    }

    /// A 3MF build item: one object placed on the plate.
    public struct BuildItem: Hashable, Sendable {
        /// Its place in the file's build, from 0.
        public var index: Int
        /// Its transform, the translation in millimeters. Applied to its parts' positions unless
        /// the file was read with ``ViewportReadOptions/appliesBuildTransforms`` off.
        public var transform: ThreeMFTransform

        public init(index: Int, transform: ThreeMFTransform) {
            self.index = index
            self.transform = transform
        }
    }

    /// A build item and its parts: one object on the plate.
    public struct PlacedItem: Hashable, Sendable {
        public var item: BuildItem
        /// Every part of the item, in the file's order.
        public var parts: [Part]

        public init(item: BuildItem, parts: [Part]) {
            self.item = item
            self.parts = parts
        }
    }

    public var parts: [Part]
    /// The unit the file was written in (its values are converted to millimeters).
    public var sourceUnit: ViewportUnit
    /// The file's format.
    public var format: ViewportFileFormat
    /// The file's own triangle count when the read reduced the mesh to
    /// ``ViewportReadOptions/targetTriangleCount``; nil when the mesh is the file's.
    public var reducedFrom: Int?

    public init(parts: [Part], sourceUnit: ViewportUnit = .millimeters, format: ViewportFileFormat,
                reducedFrom: Int? = nil) {
        self.parts = parts
        self.sourceUnit = sourceUnit
        self.format = format
        self.reducedFrom = reducedFrom
    }

    public var triangleCount: Int { parts.reduce(0) { $0 + $1.triangleCount } }

    /// A 3MF's build items in build order, each with its parts: one object per item, however
    /// many components it's made of. Empty for other formats.
    public var placedItems: [PlacedItem] {
        var items: [PlacedItem] = []
        for part in parts {
            guard let item = part.buildItem else { continue }
            if let last = items.indices.last, items[last].item == item {
                items[last].parts.append(part)
            } else if let earlier = items.firstIndex(where: { $0.item == item }) {
                items[earlier].parts.append(part)
            } else {
                items.append(PlacedItem(item: item, parts: [part]))
            }
        }
        return items.sorted { $0.item.index < $1.item.index }
    }

    /// The box around every part, in millimeters; nil for an empty mesh.
    public var bounds: (min: SIMD3<Float>, max: SIMD3<Float>)? {
        parts.compactMap(\.bounds).reduce(nil) { box, part in
            guard let box else { return part }
            return (pointwiseMin(box.min, part.min), pointwiseMax(box.max, part.max))
        }
    }

    /// Reads a file, choosing the reader from its extension (`stl`, `obj`, `ply`, `3mf`,
    /// `gltf`, `glb`, `usd`, `usda`, `usdc`, `usdz`).
    ///
    /// With the shared Rust readers, a binary STL streams from the file, so its bytes are never
    /// held whole; other formats read the whole file first. What a read costs, and the options
    /// that lower it: <doc:ReadingWithinAMemoryBudget>.
    public init(contentsOf url: URL, options: ViewportReadOptions = ViewportReadOptions()) throws {
        guard let format = ViewportFileFormat(pathExtension: url.pathExtension) else {
            throw ViewportFormatError.unsupportedFormat(url.pathExtension)
        }
        if format == .usd {
            // Model I/O reads USD whole, and the clustering is the shared readers'.
            guard options.targetTriangleCount == nil else { throw ViewportFormatError.unavailableOnThisPlatform }
            self = try USDReader.read(url: url, options: options)
            if !options.readsNormals {
                for i in parts.indices { parts[i].normals = nil }
            }
        } else {
            let folder = url.deletingLastPathComponent()
            let resource: @Sendable (String) -> Data? = { name in
                try? Data(contentsOf: folder.appendingPathComponent(name))
            }
            #if canImport(Sampo3DFormatsRust)
            // Opened here first, so a missing or unreadable file throws Foundation's error.
            let file = try FileHandle(forReadingFrom: url)
            defer { try? file.close() }
            self = try RustReaders.read(url, format: format, options: options, resource: resource)
            #else
            self = try Self.read(try Data(contentsOf: url), format: format, options: options, resource: resource)
            #endif
        }
        if parts.isEmpty || triangleCount == 0 { throw ViewportFormatError.empty }
    }

    /// Reads a file's bytes in a known format. OBJ materials and glTF buffers in other files
    /// aren't available this way; read from a URL for those.
    public init(data: Data, format: ViewportFileFormat, options: ViewportReadOptions = ViewportReadOptions()) throws {
        guard format != .usd else { throw ViewportFormatError.needsFile }
        self = try Self.read(data, format: format, options: options) { _ in nil }
        if parts.isEmpty || triangleCount == 0 { throw ViewportFormatError.empty }
    }

    /// The Rust readers when their XCFramework is linked, the Swift readers otherwise.
    static func read(_ data: Data, format: ViewportFileFormat, options: ViewportReadOptions,
                     resource: @escaping @Sendable (String) -> Data?) throws -> ViewportMesh {
        #if canImport(Sampo3DFormatsRust)
        return try RustReaders.read(data, format: format, options: options, resource: resource)
        #else
        // Reducing needs the shared readers' clustering, which the Swift readers don't have.
        guard options.targetTriangleCount == nil else { throw ViewportFormatError.unavailableOnThisPlatform }
        var mesh: ViewportMesh
        switch format {
        case .stl: mesh = try STLReader.read(data, options: options)
        case .obj: mesh = try OBJReader.read(data, options: options, resource: resource)
        case .ply: mesh = try PLYReader.read(data, options: options)
        case .threeMF: mesh = try ThreeMFReader.read(data, options: options)
        case .gltf: mesh = try GLTFReader.read(data, options: options, resource: resource)
        case .usd: throw ViewportFormatError.needsFile
        }
        if !options.readsNormals {
            for i in mesh.parts.indices { mesh.parts[i].normals = nil }
        }
        return mesh
        #endif
    }

    /// Whether files are read by the shared Rust readers (true when their XCFramework is linked).
    public static var usesSharedReaders: Bool {
        #if canImport(Sampo3DFormatsRust)
        true
        #else
        false
        #endif
    }
}

/// The 3D file formats Sampo3D reads.
public enum ViewportFileFormat: String, CaseIterable, Hashable, Sendable {
    case stl, obj, ply, threeMF, gltf, usd

    /// The format for a file extension, or nil.
    public init?(pathExtension: String) {
        switch pathExtension.lowercased() {
        case "stl": self = .stl
        case "obj": self = .obj
        case "ply": self = .ply
        case "3mf": self = .threeMF
        case "gltf", "glb": self = .gltf
        case "usd", "usda", "usdc", "usdz": self = .usd
        default: return nil
        }
    }
}

/// A length unit, as files state them.
public enum ViewportUnit: String, CaseIterable, Hashable, Sendable {
    case micrometers, millimeters, centimeters, meters, inches, feet

    /// Millimeters per unit.
    public var millimeters: Float {
        switch self {
        case .micrometers: 0.001
        case .millimeters: 1
        case .centimeters: 10
        case .meters: 1_000
        case .inches: 25.4
        case .feet: 304.8
        }
    }

    /// Millimeters per unit in `Double`, exactly as written (25.4, not `Float`'s 25.3999996…).
    var millimetersExactly: Double {
        switch self {
        case .micrometers: 0.001
        case .millimeters: 1
        case .centimeters: 10
        case .meters: 1_000
        case .inches: 25.4
        case .feet: 304.8
        }
    }
}

/// Which axis a file treats as up.
public enum ViewportUpAxis: String, Hashable, Sendable {
    case y, z
}

/// How to read a file when it doesn't say, or when you know better.
public struct ViewportReadOptions: Hashable, Sendable {
    /// The unit to assume, overriding the format's default and anything the file states.
    public var unit: ViewportUnit?
    /// The up axis to assume, overriding the format's default and anything the file states.
    public var upAxis: ViewportUpAxis?
    /// The most triangles to read; a larger file throws ``ViewportFormatError/tooLarge(triangles:)``.
    /// Counted before any reduction to ``targetTriangleCount``.
    public var maximumTriangleCount: Int
    /// 3MF only: whether each build item's transform is applied to its parts' positions (the
    /// default). Off, the parts stay in their object's own coordinates (component transforms
    /// inside the item still applied) and the item's transform is only in
    /// ``ViewportMesh/Part/buildItem``: how a kept plate reopens with each placement apart. A
    /// transform that mirrors is reflected in the winding only when applied; left beside the
    /// parts, the triangles keep the object's winding, and a caller that applies a mirroring
    /// transform flips them itself.
    public var appliesBuildTransforms: Bool
    /// Whether parts keep their normals (the default). Off, every part's normals are nil and
    /// renderers shade it flat; with the shared Rust readers an STL's corners that are the same
    /// point also become one vertex, about a quarter of the memory.
    public var readsNormals: Bool
    /// Reduce a mesh of more triangles than this to at most about this many, by vertex
    /// clustering: every corner moves to the average of the corners in its cell of a grid over
    /// the part, and triangles that collapse are dropped. A reduced part is indexed, with no
    /// normals or vertex colors, and ``ViewportMesh/reducedFrom`` keeps the file's count. Read
    /// from a URL, a binary STL is reduced as it streams, so only the reduced mesh is held;
    /// other files are read whole first. Nil (the default) never reduces. Needs the shared
    /// readers (``ViewportMesh/usesSharedReaders``); without them, and for USD, a read with a
    /// target throws ``ViewportFormatError/unavailableOnThisPlatform``.
    public var targetTriangleCount: Int?

    public init(unit: ViewportUnit? = nil, upAxis: ViewportUpAxis? = nil, maximumTriangleCount: Int = 20_000_000,
                appliesBuildTransforms: Bool = true, readsNormals: Bool = true, targetTriangleCount: Int? = nil) {
        self.unit = unit
        self.upAxis = upAxis
        self.maximumTriangleCount = maximumTriangleCount
        self.appliesBuildTransforms = appliesBuildTransforms
        self.readsNormals = readsNormals
        self.targetTriangleCount = targetTriangleCount
    }

    /// The file's numbers as they are: no scale to millimeters and no turn to Z up, whatever the
    /// file states. For a scan whose first step converts units itself, such as a `MeshRecipe`
    /// (in Sampo3DGeometry) that starts with `convertUnits`: read the recipe's source this way,
    /// or its units are converted twice.
    public static let unconverted = ViewportReadOptions(unit: .millimeters, upAxis: .z)
}

/// Why a file couldn't be read.
public enum ViewportFormatError: Error, Hashable, Sendable, LocalizedError {
    /// No reader for this extension.
    case unsupportedFormat(String)
    /// The file isn't valid in its format; the reason says where.
    case malformed(String)
    /// The file has no triangles.
    case empty
    /// More triangles than ``ViewportReadOptions/maximumTriangleCount``.
    case tooLarge(triangles: Int)
    /// This format needs a file URL (USD), or a framework this platform lacks.
    case needsFile
    case unavailableOnThisPlatform

    public var errorDescription: String? {
        switch self {
        case .unsupportedFormat(let ext): "Files ending in .\(ext) can't be opened."
        case .malformed(let reason): "The file is damaged or not in the format its name says: \(reason)."
        case .empty: "The file has no surfaces to show."
        case .tooLarge(let count): "The file has \(count) triangles, more than this view opens."
        case .needsFile: "This format can only be read from a file."
        case .unavailableOnThisPlatform: "This format can't be read on this platform."
        }
    }
}

// MARK: Shared helpers

extension ViewportMesh {
    /// Converts a point in the file's axes and unit to millimeters, Z up.
    static func convert(_ p: SIMD3<Float>, scale: Float, upAxis: ViewportUpAxis) -> SIMD3<Float> {
        switch upAxis {
        case .z: p * scale
        case .y: SIMD3(p.x, -p.z, p.y) * scale
        }
    }

    static func convertNormal(_ n: SIMD3<Float>, upAxis: ViewportUpAxis) -> SIMD3<Float> {
        upAxis == .y ? SIMD3(n.x, -n.z, n.y) : n
    }

    static func check(_ triangles: Int, _ options: ViewportReadOptions) throws {
        if triangles > options.maximumTriangleCount { throw ViewportFormatError.tooLarge(triangles: triangles) }
    }
}

/// Reads little-endian numbers from bytes.
struct ByteReader {
    let bytes: [UInt8]
    var offset = 0

    init(_ bytes: [UInt8], offset: Int = 0) {
        self.bytes = bytes
        self.offset = offset
    }

    var remaining: Int { bytes.count - offset }

    mutating func uint8() throws -> UInt8 {
        guard offset < bytes.count else { throw ViewportFormatError.malformed("unexpected end of file") }
        defer { offset += 1 }
        return bytes[offset]
    }

    mutating func uint16(bigEndian: Bool = false) throws -> UInt16 {
        guard offset + 2 <= bytes.count else { throw ViewportFormatError.malformed("unexpected end of file") }
        defer { offset += 2 }
        let a = UInt16(bytes[offset]), b = UInt16(bytes[offset + 1])
        return bigEndian ? a << 8 | b : b << 8 | a
    }

    mutating func uint32(bigEndian: Bool = false) throws -> UInt32 {
        guard offset + 4 <= bytes.count else { throw ViewportFormatError.malformed("unexpected end of file") }
        var value: UInt32 = 0
        for i in 0..<4 {
            let byte = UInt32(bytes[offset + (bigEndian ? i : 3 - i)])
            value = value << 8 | byte
        }
        offset += 4
        return value
    }

    mutating func uint64(bigEndian: Bool = false) throws -> UInt64 {
        let a = UInt64(try uint32(bigEndian: bigEndian)), b = UInt64(try uint32(bigEndian: bigEndian))
        return bigEndian ? a << 32 | b : b << 32 | a
    }

    mutating func float32(bigEndian: Bool = false) throws -> Float { Float(bitPattern: try uint32(bigEndian: bigEndian)) }
    mutating func float64(bigEndian: Bool = false) throws -> Double { Double(bitPattern: try uint64(bigEndian: bigEndian)) }

    mutating func skip(_ count: Int) throws {
        guard count >= 0, offset + count <= bytes.count else { throw ViewportFormatError.malformed("unexpected end of file") }
        offset += count
    }
}

/// Surface normal of a triangle (unit length, or zero when it's degenerate).
func faceNormal(_ a: SIMD3<Float>, _ b: SIMD3<Float>, _ c: SIMD3<Float>) -> SIMD3<Float> {
    let u = b - a, v = c - a
    let n = SIMD3(u.y * v.z - u.z * v.y, u.z * v.x - u.x * v.z, u.x * v.y - u.y * v.x)
    let length = (n * n).sum().squareRoot()
    return length > 0 ? n / length : .zero
}

/// sRGB-encoded component to linear.
func linearFromSRGB(_ c: Float) -> Float {
    c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
}
