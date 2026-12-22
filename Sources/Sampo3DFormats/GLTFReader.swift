// SPDX-License-Identifier: MPL-2.0
import Foundation

/// glTF 2.0, as `.gltf` (JSON with base64 `data:` buffers or neighbouring `.bin` files) or
/// `.glb`. Meters and Y up, as the specification says, unless the options override them.
/// Reads the default scene's node tree (matrices or translation, rotation, scale), triangle
/// primitives (`POSITION`, `NORMAL`, `COLOR_0`, indices), and each material's
/// `baseColorFactor`. Textures, skins, and morph targets are ignored.
enum GLTFReader {
    struct Document: Decodable {
        struct Scene: Decodable { var nodes: [Int]? }
        struct Node: Decodable {
            var name: String?
            var mesh: Int?
            var children: [Int]?
            var matrix: [Float]?
            var translation: [Float]?
            var rotation: [Float]?
            var scale: [Float]?
        }
        struct Mesh: Decodable {
            struct Primitive: Decodable {
                var attributes: [String: Int]
                var indices: Int?
                var material: Int?
                var mode: Int?
            }
            var name: String?
            var primitives: [Primitive]
        }
        struct Accessor: Decodable {
            var bufferView: Int?
            var byteOffset: Int?
            var componentType: Int
            var normalized: Bool?
            var count: Int
            var type: String
        }
        struct BufferView: Decodable {
            var buffer: Int
            var byteOffset: Int?
            var byteLength: Int
            var byteStride: Int?
        }
        struct Buffer: Decodable { var uri: String?; var byteLength: Int }
        struct Material: Decodable {
            struct PBR: Decodable { var baseColorFactor: [Float]? }
            var pbrMetallicRoughness: PBR?
        }
        var scene: Int?
        var scenes: [Scene]?
        var nodes: [Node]?
        var meshes: [Mesh]?
        var accessors: [Accessor]?
        var bufferViews: [BufferView]?
        var buffers: [Buffer]?
        var materials: [Material]?
    }

    static func read(_ data: Data, options: ViewportReadOptions, resource: (String) -> Data?) throws -> ViewportMesh {
        let bytes = [UInt8](data)
        var json: [UInt8]
        var binary: [UInt8]?
        if bytes.starts(with: Array("glTF".utf8)) {
            var reader = ByteReader(bytes, offset: 12)
            let jsonLength = Int(try reader.uint32())
            guard try reader.uint32() == 0x4E4F_534A, reader.offset + jsonLength <= bytes.count else {
                throw ViewportFormatError.malformed("a GLB without a JSON chunk")
            }
            json = Array(bytes[reader.offset..<(reader.offset + jsonLength)])
            try reader.skip(jsonLength)
            if reader.remaining >= 8 {
                let binLength = Int(try reader.uint32())
                if try reader.uint32() == 0x004E_4942, reader.offset + binLength <= bytes.count {
                    binary = Array(bytes[reader.offset..<(reader.offset + binLength)])
                }
            }
        } else {
            json = bytes
        }
        let document: Document
        do {
            document = try JSONDecoder().decode(Document.self, from: Data(json))
        } catch {
            throw ViewportFormatError.malformed("glTF JSON: \(error.localizedDescription)")
        }

        var buffers: [[UInt8]] = []
        for (index, buffer) in (document.buffers ?? []).enumerated() {
            if let uri = buffer.uri {
                if uri.hasPrefix("data:"), let comma = uri.firstIndex(of: ","),
                   let decoded = Data(base64Encoded: String(uri[uri.index(after: comma)...])) {
                    buffers.append([UInt8](decoded))
                } else if let file = resource(uri.removingPercentEncoding ?? uri) {
                    buffers.append([UInt8](file))
                } else {
                    throw ViewportFormatError.malformed("buffer \(index) at \(uri) is missing")
                }
            } else if let binary {
                buffers.append(binary)
            } else {
                throw ViewportFormatError.malformed("buffer \(index) has no data")
            }
        }

        func accessor(_ index: Int) throws -> (Document.Accessor, [UInt8], Int, Int) {
            guard let accessor = document.accessors?[safe: index], let viewIndex = accessor.bufferView,
                  let view = document.bufferViews?[safe: viewIndex], let buffer = buffers[safe: view.buffer] else {
                throw ViewportFormatError.malformed("accessor \(index)")
            }
            let components = ["SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4][accessor.type] ?? 0
            let size = [5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4][accessor.componentType] ?? 0
            guard components > 0, size > 0 else { throw ViewportFormatError.malformed("accessor \(index)'s type") }
            let stride = view.byteStride ?? components * size
            let start = (view.byteOffset ?? 0) + (accessor.byteOffset ?? 0)
            let end = start + stride * max(accessor.count - 1, 0) + components * size
            guard accessor.count == 0 || end <= buffer.count, end <= (view.byteOffset ?? 0) + view.byteLength || accessor.count == 0
            else { throw ViewportFormatError.malformed("accessor \(index) runs past its buffer") }
            return (accessor, buffer, start, stride)
        }

        func scalars(_ index: Int) throws -> [UInt32] {
            let (accessor, buffer, start, stride) = try accessor(index)
            var reader = ByteReader(buffer)
            return try (0..<accessor.count).map { i in
                reader.offset = start + i * stride
                switch accessor.componentType {
                case 5121: return UInt32(try reader.uint8())
                case 5123: return UInt32(try reader.uint16())
                case 5125: return try reader.uint32()
                default: throw ViewportFormatError.malformed("index accessor \(index)'s type")
                }
            }
        }

        func vectors(_ index: Int, components wanted: Int) throws -> [SIMD4<Float>] {
            let (accessor, buffer, start, stride) = try accessor(index)
            let components = ["SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4][accessor.type] ?? 0
            var reader = ByteReader(buffer)
            return try (0..<accessor.count).map { i in
                reader.offset = start + i * stride
                var value = SIMD4<Float>(0, 0, 0, 1)
                for c in 0..<min(components, 4) {
                    switch accessor.componentType {
                    case 5126: value[c] = try reader.float32()
                    case 5121: value[c] = Float(try reader.uint8()) / 255
                    case 5123: value[c] = Float(try reader.uint16()) / 65_535
                    default: throw ViewportFormatError.malformed("accessor \(index)'s component type")
                    }
                }
                _ = wanted
                return value
            }
        }

        let scale = (options.unit ?? .meters).millimeters
        let up = options.upAxis ?? .y
        var parts: [ViewportMesh.Part] = []
        var triangles = 0

        func visit(_ nodeIndex: Int, _ parent: [Float], depth: Int) throws {
            guard depth < 64, let node = document.nodes?[safe: nodeIndex] else {
                throw ViewportFormatError.malformed("node \(nodeIndex)")
            }
            let world = multiply(parent, localMatrix(node))
            if let meshIndex = node.mesh {
                guard let mesh = document.meshes?[safe: meshIndex] else { throw ViewportFormatError.malformed("mesh \(meshIndex)") }
                for primitive in mesh.primitives where (primitive.mode ?? 4) == 4 {
                    guard let positionIndex = primitive.attributes["POSITION"] else { continue }
                    let raw = try vectors(positionIndex, components: 3)
                    let positions = raw.map {
                        ViewportMesh.convert(transformPoint(world, SIMD3($0.x, $0.y, $0.z)), scale: scale, upAxis: up)
                    }
                    var indices = try primitive.indices.map(scalars) ?? (0..<UInt32(positions.count)).map { $0 }
                    indices = Array(indices.prefix(indices.count - indices.count % 3))
                    guard indices.allSatisfy({ Int($0) < positions.count }) else {
                        throw ViewportFormatError.malformed("an index past the last vertex")
                    }
                    if determinant(world) < 0 {
                        for t in stride(from: 0, to: indices.count, by: 3) { indices.swapAt(t + 1, t + 2) }
                    }
                    triangles += indices.count / 3
                    try ViewportMesh.check(triangles, options)
                    let normals = try primitive.attributes["NORMAL"].map { index in
                        try vectors(index, components: 3).map {
                            ViewportMesh.convertNormal(simdNormalize(transformDirection(world, SIMD3($0.x, $0.y, $0.z))), upAxis: up)
                        }
                    }
                    let colors = try primitive.attributes["COLOR_0"].map { try vectors($0, components: 4) }
                    var color: SIMD4<Float>?
                    if let factor = primitive.material.flatMap({ document.materials?[safe: $0] })?
                        .pbrMetallicRoughness?.baseColorFactor, factor.count == 4 {
                        color = SIMD4(factor[0], factor[1], factor[2], factor[3])
                    }
                    parts.append(ViewportMesh.Part(name: node.name ?? mesh.name, positions: positions,
                                                   normals: normals?.count == positions.count ? normals : nil,
                                                   colors: colors?.count == positions.count ? colors : nil,
                                                   indices: indices, color: color))
                }
            }
            for child in node.children ?? [] { try visit(child, world, depth: depth + 1) }
        }

        let identity: [Float] = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
        let roots: [Int]
        if let scenes = document.scenes, let scene = scenes[safe: document.scene ?? 0] {
            roots = scene.nodes ?? []
        } else {
            let children = Set((document.nodes ?? []).flatMap { $0.children ?? [] })
            roots = (0..<(document.nodes?.count ?? 0)).filter { !children.contains($0) }
        }
        for root in roots { try visit(root, identity, depth: 0) }
        return ViewportMesh(parts: parts, sourceUnit: options.unit ?? .meters, format: .gltf)
    }

    /// A node's local matrix, column-major as glTF stores it.
    static func localMatrix(_ node: Document.Node) -> [Float] {
        if let matrix = node.matrix, matrix.count == 16 { return matrix }
        let t = node.translation ?? [0, 0, 0]
        let q = node.rotation ?? [0, 0, 0, 1]
        let s = node.scale ?? [1, 1, 1]
        let (x, y, z, w) = (q[0], q[1], q[2], q[3])
        let r: [Float] = [1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w),
                          2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w),
                          2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)]
        return [r[0] * s[0], r[1] * s[0], r[2] * s[0], 0,
                r[3] * s[1], r[4] * s[1], r[5] * s[1], 0,
                r[6] * s[2], r[7] * s[2], r[8] * s[2], 0,
                t[0], t[1], t[2], 1]
    }

    static func multiply(_ a: [Float], _ b: [Float]) -> [Float] {
        var result = [Float](repeating: 0, count: 16)
        for column in 0..<4 {
            for row in 0..<4 {
                var value: Float = 0
                for k in 0..<4 { value += a[k * 4 + row] * b[column * 4 + k] }
                result[column * 4 + row] = value
            }
        }
        return result
    }

    static func transformPoint(_ m: [Float], _ p: SIMD3<Float>) -> SIMD3<Float> {
        SIMD3(m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
              m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
              m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14])
    }

    static func transformDirection(_ m: [Float], _ v: SIMD3<Float>) -> SIMD3<Float> {
        SIMD3(m[0] * v.x + m[4] * v.y + m[8] * v.z, m[1] * v.x + m[5] * v.y + m[9] * v.z, m[2] * v.x + m[6] * v.y + m[10] * v.z)
    }

    static func determinant(_ m: [Float]) -> Float {
        m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2])
    }
}

extension Array {
    subscript(safe index: Int) -> Element? { indices.contains(index) ? self[index] : nil }
}
