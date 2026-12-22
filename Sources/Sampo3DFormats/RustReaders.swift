// SPDX-License-Identifier: MPL-2.0
#if canImport(Sampo3DFormatsRust)
import Foundation
import Sampo3DFormatsRust

/// The Rust readers (`rust/`, shared with Android), used whenever their XCFramework is linked.
enum RustReaders {
    static func read(_ data: Data, format: ViewportFileFormat, options: ViewportReadOptions,
                     resource: @escaping @Sendable (String) -> Data?) throws -> ViewportMesh {
        let ffiFormat: FfiFormat = switch format {
        case .stl: .stl
        case .obj: .obj
        case .ply: .ply
        case .threeMF: .threeMf
        case .gltf: .gltf
        case .usd: throw ViewportFormatError.needsFile
        }
        let ffiOptions = FfiReadOptions(unit: options.unit.map(unit), upAxis: options.upAxis.map { $0 == .y ? .y : .z },
                                        maximumTriangles: UInt64(max(options.maximumTriangleCount, 0)),
                                        applyBuildTransforms: options.appliesBuildTransforms)
        let mesh: FfiMesh
        do {
            mesh = try readMesh(data: data, format: ffiFormat, options: ffiOptions, resources: Loader(resource))
        } catch let error as FfiFormatError {
            switch error {
            case .Malformed(let reason): throw ViewportFormatError.malformed(reason)
            case .Empty: throw ViewportFormatError.empty
            case .TooLarge(let triangles): throw ViewportFormatError.tooLarge(triangles: Int(clamping: triangles))
            }
        }
        return ViewportMesh(parts: try mesh.parts.map(part), sourceUnit: unit(mesh.sourceUnit), format: format)
    }

    private static func part(_ part: FfiPart) throws -> ViewportMesh.Part {
        func vectors3(_ flat: [Float]) -> [SIMD3<Float>] {
            stride(from: 0, to: flat.count - 2, by: 3).map { SIMD3(flat[$0], flat[$0 + 1], flat[$0 + 2]) }
        }
        func vectors4(_ flat: [Float]) -> [SIMD4<Float>] {
            stride(from: 0, to: flat.count - 3, by: 4).map { SIMD4(flat[$0], flat[$0 + 1], flat[$0 + 2], flat[$0 + 3]) }
        }
        var buildItem: ViewportMesh.BuildItem?
        if let item = part.buildItem {
            // The core refuses a transform that isn't finite; one here is a broken promise.
            guard let transform = ThreeMFTransform(values: item.transform) else {
                throw ViewportFormatError.malformed("a build item's transform isn't finite")
            }
            buildItem = ViewportMesh.BuildItem(index: Int(clamping: item.index), transform: transform)
        }
        return ViewportMesh.Part(name: part.name, positions: vectors3(part.positions), normals: part.normals.map(vectors3),
                                 colors: part.colors.map(vectors4), indices: part.indices,
                                 color: part.color.flatMap { vectors4($0).first }, buildItem: buildItem)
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
