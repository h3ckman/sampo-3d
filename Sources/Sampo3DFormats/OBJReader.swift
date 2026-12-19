// SPDX-License-Identifier: MPL-2.0
import Foundation

/// Wavefront OBJ with MTL colors. Millimeters and Z up unless the options say otherwise (the
/// convention of 3D-printing tools; OBJ files don't say).
///
/// Reads `v` (with optional per-vertex RGB), `vn`, `f` (any polygon, fanned into triangles;
/// `v`, `v/t`, `v//n`, `v/t/n`; negative indices), `o` and `g` (parts), `usemtl` and `mtllib`
/// (`Kd` colors). Other statements are ignored.
enum OBJReader {
    static func read(_ data: Data, options: ViewportReadOptions,
                     resource: (String) -> Data?) throws -> ViewportMesh {
        let scale = (options.unit ?? .millimeters).millimeters
        let up = options.upAxis ?? .z
        let text = String(decoding: data, as: UTF8.self)

        var vertices: [SIMD3<Float>] = []
        var vertexColors: [SIMD3<Float>?] = []
        var normals: [SIMD3<Float>] = []
        var materials: [String: SIMD4<Float>] = [:]

        struct Builder {
            var name: String?
            var material: String?
            var positions: [SIMD3<Float>] = []
            var normals: [SIMD3<Float>] = []
            var colors: [SIMD4<Float>] = []
            var hasNormals = true
            var hasColors = false
            var indices: [UInt32] = []
        }
        var parts: [Builder] = []
        var current = Builder()
        var triangles = 0

        func finish() {
            if !current.indices.isEmpty { parts.append(current) }
        }

        func index(_ token: Substring, count: Int) throws -> Int? {
            guard !token.isEmpty else { return nil }
            guard let value = Int(token) else { throw ViewportFormatError.malformed("an index \"\(token)\"") }
            let resolved = value < 0 ? count + value : value - 1
            guard resolved >= 0, resolved < count else { throw ViewportFormatError.malformed("index \(value) out of range") }
            return resolved
        }

        for rawLine in text.split(omittingEmptySubsequences: true, whereSeparator: { $0 == "\n" || $0 == "\r" }) {
            let line = rawLine.split(separator: "#", maxSplits: 1, omittingEmptySubsequences: false).first ?? ""
            let fields = line.split(whereSeparator: { $0 == " " || $0 == "\t" })
            guard let keyword = fields.first else { continue }
            switch keyword {
            case "v":
                guard fields.count >= 4, let x = Float(fields[1]), let y = Float(fields[2]), let z = Float(fields[3]) else {
                    throw ViewportFormatError.malformed("a vertex without three numbers")
                }
                vertices.append(SIMD3(x, y, z))
                if fields.count >= 7, let r = Float(fields[4]), let g = Float(fields[5]), let b = Float(fields[6]) {
                    vertexColors.append(SIMD3(r, g, b))
                } else {
                    vertexColors.append(nil)
                }
            case "vn":
                guard fields.count >= 4, let x = Float(fields[1]), let y = Float(fields[2]), let z = Float(fields[3]) else {
                    throw ViewportFormatError.malformed("a normal without three numbers")
                }
                normals.append(SIMD3(x, y, z))
            case "f":
                var corners: [(Int, Int?)] = []
                for field in fields.dropFirst() {
                    let pieces = field.split(separator: "/", omittingEmptySubsequences: false)
                    guard let v = try index(pieces[0], count: vertices.count) else {
                        throw ViewportFormatError.malformed("a face corner without a vertex")
                    }
                    let n = pieces.count >= 3 ? try index(pieces[2], count: normals.count) : nil
                    corners.append((v, n))
                }
                guard corners.count >= 3 else { continue }
                triangles += corners.count - 2
                try ViewportMesh.check(triangles, options)
                let base = UInt32(current.positions.count)
                for (v, n) in corners {
                    current.positions.append(ViewportMesh.convert(vertices[v], scale: scale, upAxis: up))
                    if let n {
                        current.normals.append(ViewportMesh.convertNormal(simdNormalize(normals[n]), upAxis: up))
                    } else {
                        current.hasNormals = false
                        current.normals.append(.zero)
                    }
                    if let color = vertexColors[v] {
                        current.hasColors = true
                        current.colors.append(SIMD4(linearFromSRGB(color.x), linearFromSRGB(color.y), linearFromSRGB(color.z), 1))
                    } else {
                        current.colors.append(SIMD4(1, 1, 1, 1))
                    }
                }
                for k in 1..<(corners.count - 1) {
                    current.indices += [base, base + UInt32(k), base + UInt32(k + 1)]
                }
            case "o", "g":
                finish()
                let name = fields.dropFirst().joined(separator: " ")
                current = Builder(name: name.isEmpty ? nil : name, material: current.material)
            case "usemtl":
                let name = fields.dropFirst().joined(separator: " ")
                if !current.indices.isEmpty {
                    finish()
                    current = Builder(name: current.name, material: name)
                } else {
                    current.material = name
                }
            case "mtllib":
                for file in fields.dropFirst() {
                    if let library = resource(String(file)) { materials.merge(parseMTL(library)) { $1 } }
                }
            default:
                continue
            }
        }
        finish()

        let result = parts.map { builder in
            ViewportMesh.Part(name: builder.name, positions: builder.positions,
                              normals: builder.hasNormals ? builder.normals : nil,
                              colors: builder.hasColors ? builder.colors : nil,
                              indices: builder.indices,
                              color: builder.material.flatMap { materials[$0] })
        }
        return ViewportMesh(parts: result, sourceUnit: options.unit ?? .millimeters, format: .obj)
    }

    /// Diffuse colors (`Kd`, sRGB) by material name, as linear RGBA (`d` or `Tr` for opacity).
    static func parseMTL(_ data: Data) -> [String: SIMD4<Float>] {
        var result: [String: SIMD4<Float>] = [:]
        var name: String?
        for rawLine in String(decoding: data, as: UTF8.self).split(whereSeparator: { $0 == "\n" || $0 == "\r" }) {
            let fields = rawLine.split(whereSeparator: { $0 == " " || $0 == "\t" })
            guard let keyword = fields.first else { continue }
            switch keyword {
            case "newmtl":
                name = fields.dropFirst().joined(separator: " ")
                if let name { result[name] = SIMD4(0.8, 0.8, 0.8, 1) }
            case "Kd":
                guard let name, fields.count >= 4, let r = Float(fields[1]), let g = Float(fields[2]), let b = Float(fields[3])
                else { continue }
                result[name] = SIMD4(linearFromSRGB(r), linearFromSRGB(g), linearFromSRGB(b), result[name]?.w ?? 1)
            case "d":
                if let name, fields.count >= 2, let d = Float(fields[1]) { result[name]?.w = d }
            case "Tr":
                if let name, fields.count >= 2, let tr = Float(fields[1]) { result[name]?.w = 1 - tr }
            default:
                continue
            }
        }
        return result
    }
}

func simdNormalize(_ v: SIMD3<Float>) -> SIMD3<Float> {
    let length = (v * v).sum().squareRoot()
    return length > 0 ? v / length : v
}
