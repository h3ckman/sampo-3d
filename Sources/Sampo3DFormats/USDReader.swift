// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(ModelIO)
import ModelIO
#endif

/// USD (`.usd`, `.usda`, `.usdc`, `.usdz`) through Apple's Model I/O, which reads every USD
/// flavor; elsewhere it throws ``ViewportFormatError/unavailableOnThisPlatform``.
///
/// The up axis comes from the stage (`MDLAsset.upAxis`). The unit comes from `metersPerUnit`
/// when the stage is text that states it; otherwise meters, which is what Apple's tools write
/// (`ViewportReadOptions.unit` overrides either).
enum USDReader {
    static func read(url: URL, options: ViewportReadOptions) throws -> ViewportMesh {
        #if canImport(ModelIO)
        let asset = MDLAsset(url: url)
        let up: ViewportUpAxis = options.upAxis ?? (abs(asset.upAxis.z) > abs(asset.upAxis.y) ? .z : .y)
        let unit = options.unit ?? statedUnit(url) ?? .meters
        let scale = unit.millimeters
        var parts: [ViewportMesh.Part] = []
        var triangles = 0
        for object in asset.childObjects(of: MDLMesh.self) {
            guard let mesh = object as? MDLMesh,
                  let positions = mesh.vertexAttributeData(forAttributeNamed: MDLVertexAttributePosition, as: .float3)
            else { continue }
            let normals = mesh.vertexAttributeData(forAttributeNamed: MDLVertexAttributeNormal, as: .float3)
            let world = MDLTransform.globalTransform(with: mesh, atTime: 0)
            let linear = simd_float3x3(SIMD3(world.columns.0.x, world.columns.0.y, world.columns.0.z),
                                       SIMD3(world.columns.1.x, world.columns.1.y, world.columns.1.z),
                                       SIMD3(world.columns.2.x, world.columns.2.y, world.columns.2.z))
            func float3(_ data: MDLVertexAttributeData, _ i: Int) -> SIMD3<Float> {
                let base = data.dataStart.advanced(by: i * data.stride).assumingMemoryBound(to: Float.self)
                return SIMD3(base[0], base[1], base[2])
            }
            let count = mesh.vertexCount
            let points = (0..<count).map { i -> SIMD3<Float> in
                let p = world * SIMD4(float3(positions, i), 1)
                return ViewportMesh.convert(SIMD3(p.x, p.y, p.z), scale: scale, upAxis: up)
            }
            let vertexNormals = normals.map { data in
                (0..<count).map { ViewportMesh.convertNormal(simdNormalize(linear * float3(data, $0)), upAxis: up) }
            }
            for case let submesh as MDLSubmesh in mesh.submeshes ?? [] where submesh.geometryType == .triangles {
                let buffer = submesh.indexBuffer(asIndexType: .uInt32).map()
                let indices = Array(UnsafeBufferPointer(start: buffer.bytes.assumingMemoryBound(to: UInt32.self),
                                                        count: submesh.indexCount))
                guard indices.allSatisfy({ Int($0) < count }) else { throw ViewportFormatError.malformed("an index past the last vertex") }
                triangles += indices.count / 3
                try ViewportMesh.check(triangles, options)
                var color: SIMD4<Float>?
                if let property = submesh.material?.property(with: .baseColor), property.type == .float3 || property.type == .float4 {
                    color = property.type == .float4 ? property.float4Value : SIMD4(property.float3Value, 1)
                }
                parts.append(ViewportMesh.Part(name: mesh.name.isEmpty ? nil : mesh.name, positions: points,
                                               normals: vertexNormals, indices: indices, color: color))
            }
        }
        return ViewportMesh(parts: parts, sourceUnit: unit, format: .usd)
        #else
        throw ViewportFormatError.unavailableOnThisPlatform
        #endif
    }

    /// `metersPerUnit` from a text stage's metadata, when it's there.
    static func statedUnit(_ url: URL) -> ViewportUnit? {
        guard ["usda", "usd"].contains(url.pathExtension.lowercased()),
              let head = try? FileHandle(forReadingFrom: url).read(upToCount: 4_096),
              let text = String(data: head, encoding: .utf8),
              let range = text.range(of: "metersPerUnit") else { return nil }
        let rest = text[range.upperBound...].drop { $0 == " " || $0 == "=" }
        guard let value = Double(rest.prefix { "0123456789.eE-".contains($0) }) else { return nil }
        return ViewportUnit.allCases.first { abs(Double($0.millimeters) / 1_000 - value) < value * 1e-6 }
    }
}
