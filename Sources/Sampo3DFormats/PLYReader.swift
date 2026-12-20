// SPDX-License-Identifier: MPL-2.0
import Foundation

/// PLY (Stanford), ASCII or binary in either byte order. Millimeters and Z up unless the
/// options say otherwise. Reads the `vertex` element (`x y z`, optional `nx ny nz`,
/// `red green blue [alpha]`) and the `face` element's index list (polygons fanned into
/// triangles); other elements are skipped.
enum PLYReader {
    enum Encoding { case ascii, little, big }

    struct Property {
        var name: String
        var type: String
        /// For lists: the count's type.
        var countType: String?
    }

    struct Element {
        var name: String
        var count: Int
        var properties: [Property] = []
    }

    static func read(_ data: Data, options: ViewportReadOptions) throws -> ViewportMesh {
        let bytes = [UInt8](data)
        guard bytes.starts(with: Array("ply".utf8)) else { throw ViewportFormatError.malformed("no \"ply\" header") }
        guard let headerEnd = find(Array("end_header".utf8), in: bytes) else {
            throw ViewportFormatError.malformed("no end_header")
        }
        var bodyStart = headerEnd + "end_header".utf8.count
        while bodyStart < bytes.count, bytes[bodyStart] == 0x0D { bodyStart += 1 }
        if bodyStart < bytes.count, bytes[bodyStart] == 0x0A { bodyStart += 1 }

        var encoding = Encoding.ascii
        var elements: [Element] = []
        for line in String(decoding: bytes[..<headerEnd], as: UTF8.self).split(whereSeparator: \.isNewline) {
            let fields = line.split(separator: " ").map(String.init)
            guard let keyword = fields.first else { continue }
            switch keyword {
            case "format":
                guard fields.count >= 2 else { throw ViewportFormatError.malformed("format line") }
                switch fields[1] {
                case "ascii": encoding = .ascii
                case "binary_little_endian": encoding = .little
                case "binary_big_endian": encoding = .big
                default: throw ViewportFormatError.malformed("format \(fields[1])")
                }
            case "element":
                guard fields.count >= 3, let count = Int(fields[2]), count >= 0 else {
                    throw ViewportFormatError.malformed("element line")
                }
                elements.append(Element(name: fields[1], count: count))
            case "property":
                guard !elements.isEmpty else { throw ViewportFormatError.malformed("a property before any element") }
                if fields.count >= 5, fields[1] == "list" {
                    elements[elements.count - 1].properties.append(Property(name: fields[4], type: fields[3], countType: fields[2]))
                } else if fields.count >= 3 {
                    elements[elements.count - 1].properties.append(Property(name: fields[2], type: fields[1]))
                }
            default:
                continue
            }
        }

        let scale = (options.unit ?? .millimeters).millimeters
        let up = options.upAxis ?? .z
        var positions: [SIMD3<Float>] = []
        var normals: [SIMD3<Float>] = []
        var colors: [SIMD4<Float>] = []
        var indices: [UInt32] = []
        var source = Source(bytes: bytes, offset: bodyStart, encoding: encoding)

        for element in elements {
            // Elements with properties take at least a byte each; ones without carry nothing.
            if element.properties.isEmpty { continue }
            guard element.count <= source.reader.remaining else {
                throw ViewportFormatError.malformed("\(element.count) \(element.name) elements in \(bytes.count) bytes")
            }
            let names = element.properties.map(\.name)
            let hasNormals = ["nx", "ny", "nz"].allSatisfy(names.contains)
            let hasColors = ["red", "green", "blue"].allSatisfy(names.contains)
            for _ in 0..<element.count {
                var values: [String: Double] = [:]
                var list: [Double] = []
                for property in element.properties {
                    if let countType = property.countType {
                        let count = Int(try source.number(countType))
                        guard count >= 0, count < 1_000_000 else { throw ViewportFormatError.malformed("a list of \(count)") }
                        var items: [Double] = []
                        for _ in 0..<count { items.append(try source.number(property.type)) }
                        if property.name == "vertex_indices" || property.name == "vertex_index" { list = items }
                    } else {
                        values[property.name] = try source.number(property.type)
                    }
                }
                switch element.name {
                case "vertex":
                    guard let x = values["x"], let y = values["y"], let z = values["z"] else {
                        throw ViewportFormatError.malformed("a vertex without x, y and z")
                    }
                    positions.append(ViewportMesh.convert(SIMD3(Float(x), Float(y), Float(z)), scale: scale, upAxis: up))
                    if hasNormals {
                        normals.append(ViewportMesh.convertNormal(
                            simdNormalize(SIMD3(Float(values["nx"]!), Float(values["ny"]!), Float(values["nz"]!))), upAxis: up))
                    }
                    if hasColors {
                        let maximum: Float = element.properties.first { $0.name == "red" }?.type.contains("float") == true ? 1 : 255
                        func channel(_ name: String) -> Float { Float(values[name] ?? Double(maximum)) / maximum }
                        colors.append(SIMD4(linearFromSRGB(channel("red")), linearFromSRGB(channel("green")),
                                            linearFromSRGB(channel("blue")), channel("alpha")))
                    }
                case "face":
                    guard list.count >= 3 else { continue }
                    let corners = list.map { UInt32(clamping: Int($0)) }
                    for k in 1..<(corners.count - 1) { indices += [corners[0], corners[k], corners[k + 1]] }
                    try ViewportMesh.check(indices.count / 3, options)
                default:
                    continue
                }
            }
        }
        guard indices.allSatisfy({ Int($0) < positions.count }) else {
            throw ViewportFormatError.malformed("a face index past the last vertex")
        }
        let part = ViewportMesh.Part(positions: positions, normals: normals.isEmpty ? nil : normals,
                                     colors: colors.isEmpty ? nil : colors, indices: indices)
        return ViewportMesh(parts: [part], sourceUnit: options.unit ?? .millimeters, format: .ply)
    }

    static func find(_ needle: [UInt8], in haystack: [UInt8]) -> Int? {
        guard needle.count <= haystack.count else { return nil }
        for start in 0...(haystack.count - needle.count) where haystack[start] == needle[0] {
            if Array(haystack[start..<(start + needle.count)]) == needle { return start }
        }
        return nil
    }

    /// Numbers from the body, as text tokens or binary values.
    struct Source {
        var reader: ByteReader
        let encoding: Encoding

        init(bytes: [UInt8], offset: Int, encoding: Encoding) {
            reader = ByteReader(bytes, offset: offset)
            self.encoding = encoding
        }

        mutating func number(_ type: String) throws -> Double {
            if encoding == .ascii { return try token() }
            let big = encoding == .big
            switch type {
            case "char", "int8": return Double(Int8(bitPattern: try reader.uint8()))
            case "uchar", "uint8": return Double(try reader.uint8())
            case "short", "int16": return Double(Int16(bitPattern: try reader.uint16(bigEndian: big)))
            case "ushort", "uint16": return Double(try reader.uint16(bigEndian: big))
            case "int", "int32": return Double(Int32(bitPattern: try reader.uint32(bigEndian: big)))
            case "uint", "uint32": return Double(try reader.uint32(bigEndian: big))
            case "float", "float32": return Double(try reader.float32(bigEndian: big))
            case "double", "float64": return try reader.float64(bigEndian: big)
            default: throw ViewportFormatError.malformed("property type \(type)")
            }
        }

        private mutating func token() throws -> Double {
            while reader.remaining > 0, [0x20, 0x09, 0x0A, 0x0D].contains(reader.bytes[reader.offset]) { reader.offset += 1 }
            let start = reader.offset
            while reader.remaining > 0, ![0x20, 0x09, 0x0A, 0x0D].contains(reader.bytes[reader.offset]) { reader.offset += 1 }
            guard reader.offset > start,
                  let value = Double(String(decoding: reader.bytes[start..<reader.offset], as: UTF8.self)) else {
                throw ViewportFormatError.malformed("a missing or bad number")
            }
            return value
        }
    }
}
