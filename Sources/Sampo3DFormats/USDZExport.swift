// SPDX-License-Identifier: MPL-2.0
import Foundation

extension ViewportMesh {
    /// Writes the mesh as USDZ for AR Quick Look and sharing.
    ///
    /// USDZ for AR is meters with Y up, so millimeters with Z up are converted: a 20 mm part
    /// appears 2 cm across in AR. Each part keeps its name and color, as a `UsdPreviewSurface`.
    public func writeUSDZ(to url: URL) throws {
        try Self.writeUSDZ(parts.map { ($0, { $0 }) }, to: url)
    }

    /// Writes parts, each moved by its transform (millimeters, Z up), as one USDZ file.
    public static func writeUSDZ(_ items: [(part: Part, transform: (SIMD3<Float>) -> SIMD3<Float>)], to url: URL) throws {
        try USDZPackage.write([("model.usda", Data(usda(items).utf8))], to: url)
    }

    /// The stage as USD text: one mesh and one material per part, meters, Y up.
    static func usda(_ items: [(part: Part, transform: (SIMD3<Float>) -> SIMD3<Float>)]) throws -> String {
        func number(_ value: Float) -> String { value.isFinite ? "\(value)" : "0" }
        func tuple(_ v: SIMD3<Float>) -> String { "(\(number(v.x)), \(number(v.y)), \(number(v.z)))" }
        var meshes = "", materials = ""
        var used = Set<String>()
        for (index, item) in items.enumerated() {
            let part = item.part
            guard part.indices.count >= 3 else { continue }
            // Millimeters, Z up → meters, Y up.
            let points = part.positions.map { p -> SIMD3<Float> in
                let w = item.transform(p)
                return SIMD3(w.x, w.z, -w.y) * 0.001
            }
            var normals = [SIMD3<Float>](repeating: .zero, count: points.count)
            let indices = Array(part.indices.prefix(part.indices.count - part.indices.count % 3))
            for t in stride(from: 0, to: indices.count, by: 3) {
                let a = Int(indices[t]), b = Int(indices[t + 1]), c = Int(indices[t + 2])
                guard a < points.count, b < points.count, c < points.count else {
                    throw ViewportFormatError.malformed("an index past the last vertex")
                }
                let n = faceNormal(points[a], points[b], points[c])
                normals[a] += n; normals[b] += n; normals[c] += n
            }
            var name = usdName(part.name, index)
            while used.contains(name) { name += "_\(index)" }
            used.insert(name)
            let low = points.reduce(SIMD3<Float>(repeating: .infinity)) { pointwiseMin($0, $1) }
            let high = points.reduce(SIMD3<Float>(repeating: -.infinity)) { pointwiseMax($0, $1) }
            let color = part.color ?? part.colors?.first ?? SIMD4(0.55, 0.62, 0.72, 1)
            meshes += """

                    def Mesh "\(name)" (
                        prepend apiSchemas = ["MaterialBindingAPI"]
                    )
                    {
                        float3[] extent = [\(tuple(low)), \(tuple(high))]
                        int[] faceVertexCounts = [\(Array(repeating: "3", count: indices.count / 3).joined(separator: ", "))]
                        int[] faceVertexIndices = [\(indices.map(String.init).joined(separator: ", "))]
                        rel material:binding = </Model/Materials/\(name)Material>
                        normal3f[] normals = [\(normals.map { tuple(simdNormalize($0)) }.joined(separator: ", "))] (
                            interpolation = "vertex"
                        )
                        point3f[] points = [\(points.map(tuple).joined(separator: ", "))]
                        uniform token subdivisionScheme = "none"
                    }

            """
            materials += """

                        def Material "\(name)Material"
                        {
                            token outputs:surface.connect = </Model/Materials/\(name)Material/Surface.outputs:surface>

                            def Shader "Surface"
                            {
                                uniform token info:id = "UsdPreviewSurface"
                                color3f inputs:diffuseColor = \(tuple(SIMD3(color.x, color.y, color.z)))
                                float inputs:metallic = 0
                                float inputs:opacity = \(number(color.w))
                                float inputs:roughness = 0.55
                                token outputs:surface
                            }
                        }

            """
        }
        return """
            #usda 1.0
            (
                defaultPrim = "Model"
                metersPerUnit = 1
                upAxis = "Y"
            )

            def Xform "Model" (
                kind = "component"
            )
            {
            \(meshes)
                def Scope "Materials"
                {
            \(materials)
                }
            }

            """
    }

    /// USD prim names are identifiers: letters, digits, and underscores, not starting with a digit.
    static func usdName(_ name: String?, _ index: Int) -> String {
        let cleaned = String((name ?? "").map { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_") ? $0 : "_" })
        guard let first = cleaned.first, !first.isNumber else { return "Part\(index)" + cleaned }
        return cleaned
    }
}

/// Writes USDZ packages: a ZIP archive, stored (not compressed), with each file's data aligned
/// to 64 bytes through padding in the local header's extra field (USDZ specification).
enum USDZPackage {
    static func write(_ files: [(name: String, data: Data)], to url: URL) throws {
        var archive = Data()
        var directory = Data()
        func le16(_ v: Int) -> [UInt8] { [UInt8(v & 0xFF), UInt8((v >> 8) & 0xFF)] }
        func le32(_ v: UInt32) -> [UInt8] { (0..<4).map { UInt8((v >> (8 * $0)) & 0xFF) } }
        for file in files {
            let name = Array(file.name.utf8)
            let crc = crc32(file.data)
            let size = UInt32(file.data.count)
            let offset = UInt32(archive.count)
            let headerLength = 30 + name.count
            let padding = (64 - (archive.count + headerLength + 4) % 64) % 64
            // An extra field of our own (ID 0x1986, as Pixar's packager uses) holding the padding.
            let extra = le16(0x1986) + le16(padding) + [UInt8](repeating: 0, count: padding)
            archive.append(contentsOf: le32(0x0403_4B50) + le16(20) + le16(0) + le16(0) + le16(0) + le16(0x21) + le32(crc)
                           + le32(size) + le32(size) + le16(name.count) + le16(extra.count) + name + extra)
            archive.append(file.data)
            directory.append(contentsOf: le32(0x0201_4B50) + le16(20) + le16(20) + le16(0) + le16(0) + le16(0) + le16(0x21)
                             + le32(crc) + le32(size) + le32(size) + le16(name.count) + le16(0) + le16(0) + le16(0)
                             + le16(0) + le32(0) + le32(offset) + name)
        }
        let directoryOffset = UInt32(archive.count)
        archive.append(directory)
        archive.append(contentsOf: le32(0x0605_4B50) + le16(0) + le16(0) + le16(files.count) + le16(files.count)
                       + le32(UInt32(directory.count)) + le32(directoryOffset) + le16(0))
        try archive.write(to: url)
    }

    static func crc32(_ data: Data) -> UInt32 {
        var table = [UInt32](repeating: 0, count: 256)
        for i in 0..<256 {
            var c = UInt32(i)
            for _ in 0..<8 { c = c & 1 != 0 ? 0xEDB8_8320 ^ (c >> 1) : c >> 1 }
            table[i] = c
        }
        var crc: UInt32 = 0xFFFF_FFFF
        for byte in data { crc = table[Int((crc ^ UInt32(byte)) & 0xFF)] ^ (crc >> 8) }
        return crc ^ 0xFFFF_FFFF
    }
}

