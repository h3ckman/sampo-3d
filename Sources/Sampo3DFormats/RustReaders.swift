// SPDX-License-Identifier: MPL-2.0
#if canImport(Sampo3DFormatsRust)
import Foundation
import Sampo3DFormatsRust

/// The Rust readers (`rust/`, shared with Android), used whenever their XCFramework is linked.
enum RustReaders {
    /// Reads bytes in memory.
    static func read(_ data: Data, format: ViewportFileFormat, options: ViewportReadOptions,
                     resource: @escaping @Sendable (String) -> Data?) throws -> ViewportMesh {
        try mesh(format: format) { ffiFormat in
            try readMesh(data: data, format: ffiFormat, options: ffiOptions(options), resources: Loader(resource))
        }
    }

    /// Reads a file by its path, so a binary STL streams from it.
    static func read(_ url: URL, format: ViewportFileFormat, options: ViewportReadOptions,
                     resource: @escaping @Sendable (String) -> Data?) throws -> ViewportMesh {
        try mesh(format: format) { ffiFormat in
            try readMeshFile(path: url.path, format: ffiFormat, options: ffiOptions(options), resources: Loader(resource))
        }
    }

    private static func mesh(format: ViewportFileFormat, read: (FfiFormat) throws -> FfiReadMesh) throws -> ViewportMesh {
        let ffiFormat: FfiFormat = switch format {
        case .stl: .stl
        case .obj: .obj
        case .ply: .ply
        case .threeMF: .threeMf
        case .gltf: .gltf
        case .usd: throw ViewportFormatError.needsFile
        }
        let mesh: FfiReadMesh
        do {
            mesh = try read(ffiFormat)
        } catch let error as FfiFormatError {
            switch error {
            case .Malformed(let reason): throw ViewportFormatError.malformed(reason)
            case .Empty: throw ViewportFormatError.empty
            case .TooLarge(let triangles): throw ViewportFormatError.tooLarge(triangles: Int(clamping: triangles))
            case .Unreadable(let reason):
                throw CocoaError(.fileReadUnknown, userInfo: [NSLocalizedFailureReasonErrorKey: reason])
            }
        }
        let info = mesh.info()
        var parts: [ViewportMesh.Part] = []
        parts.reserveCapacity(info.parts.count)
        for (i, partInfo) in info.parts.enumerated() {
            parts.append(try part(UInt64(i), partInfo, of: mesh))
        }
        return ViewportMesh(parts: parts, sourceUnit: unit(info.sourceUnit), format: format,
                            reducedFrom: info.reducedFrom.map { Int(clamping: $0) })
    }

    private static func ffiOptions(_ options: ViewportReadOptions) -> FfiReadOptions {
        FfiReadOptions(unit: options.unit.map(unit), upAxis: options.upAxis.map { $0 == .y ? .y : .z },
                       maximumTriangles: UInt64(max(options.maximumTriangleCount, 0)),
                       applyBuildTransforms: options.appliesBuildTransforms, readNormals: options.readsNormals,
                       targetTriangles: options.targetTriangleCount.map { UInt64(max($0, 0)) })
    }

    /// Items taken a call at a time: a few megabytes, so a big array never crosses whole.
    private static let piece: UInt64 = 1 << 18

    /// `count` items taken from the end, a piece at a time, each piece written in place as it
    /// comes, so the reader's array shrinks as this one fills.
    private static func takeAll<Item, Flat>(count: UInt64, zero: Item, width: Int,
                                            take: (UInt64) -> [Flat], item: (ArraySlice<Flat>) -> Item) throws -> [Item] {
        try [Item](unsafeUninitializedCapacity: Int(count)) { buffer, initialized in
            var end = buffer.count
            defer {
                // Whatever happens, every item is initialized: a short reader leaves zeros.
                if end > 0, let start = buffer.baseAddress { start.initialize(repeating: zero, count: end) }
                initialized = buffer.count
            }
            while end > 0 {
                let flat = take(piece)
                let n = flat.count / width
                guard n > 0, n <= end, let start = buffer.baseAddress else {
                    throw ViewportFormatError.malformed("the reader gave \(buffer.count - end) of \(buffer.count) items")
                }
                for i in 0..<n {
                    (start + end - n + i).initialize(to: item(flat[(i * width)..<(i * width + width)]))
                }
                end -= n
            }
        }
    }

    private static func vectors3(count: UInt64, _ take: (UInt64) -> [Float]) throws -> [SIMD3<Float>] {
        try takeAll(count: count, zero: .zero, width: 3, take: take) { v in
            SIMD3(v[v.startIndex], v[v.startIndex + 1], v[v.startIndex + 2])
        }
    }

    private static func vectors4(count: UInt64, _ take: (UInt64) -> [Float]) throws -> [SIMD4<Float>] {
        try takeAll(count: count, zero: .zero, width: 4, take: take) { v in
            SIMD4(v[v.startIndex], v[v.startIndex + 1], v[v.startIndex + 2], v[v.startIndex + 3])
        }
    }

    /// A part's arrays, taken a piece at a time, so the reader lets go of each as it's copied.
    private static func part(_ index: UInt64, _ info: FfiPartInfo, of mesh: FfiReadMesh) throws -> ViewportMesh.Part {
        var buildItem: ViewportMesh.BuildItem?
        if let item = info.buildItem {
            // The core refuses a transform that isn't finite; one here is a broken promise.
            guard let transform = ThreeMFTransform(values: item.transform) else {
                throw ViewportFormatError.malformed("a build item's transform isn't finite")
            }
            buildItem = ViewportMesh.BuildItem(index: Int(clamping: item.index), transform: transform)
        }
        let indices = try takeAll(count: info.indexCount, zero: UInt32(0), width: 1,
                                  take: { mesh.takeIndices(part: index, count: $0) }) { $0[$0.startIndex] }
        let positions = try vectors3(count: info.vertexCount) { mesh.takePositions(part: index, count: $0) }
        let normals = info.hasNormals
            ? try vectors3(count: info.vertexCount) { mesh.takeNormals(part: index, count: $0) } : nil
        let colors = info.hasColors
            ? try vectors4(count: info.vertexCount) { mesh.takeColors(part: index, count: $0) } : nil
        var color: SIMD4<Float>?
        if let c = info.color, c.count == 4 { color = SIMD4(c[0], c[1], c[2], c[3]) }
        return ViewportMesh.Part(name: info.name, positions: positions, normals: normals, colors: colors,
                                 indices: indices, color: color, buildItem: buildItem)
    }

    private static func unit(_ unit: ViewportUnit) -> FfiUnit {
        switch unit {
        case .micrometers: .micrometers
        case .millimeters: .millimeters
        case .centimeters: .centimeters
        case .meters: .meters
        case .inches: .inches
        case .feet: .feet
        }
    }

    private static func unit(_ unit: FfiUnit) -> ViewportUnit {
        switch unit {
        case .micrometers: .micrometers
        case .millimeters: .millimeters
        case .centimeters: .centimeters
        case .meters: .meters
        case .inches: .inches
        case .feet: .feet
        }
    }

    private final class Loader: FfiResources {
        let resource: @Sendable (String) -> Data?
        init(_ resource: @escaping @Sendable (String) -> Data?) { self.resource = resource }
        func load(name: String) -> Data? { resource(name) }
    }
}
#endif
