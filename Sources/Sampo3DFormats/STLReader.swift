// SPDX-License-Identifier: MPL-2.0
import Foundation

/// STL, ASCII or binary. Millimeters and Z up unless the options say otherwise.
///
/// Hardened against the files found in the wild: binary files whose header starts with
/// "solid", ASCII files with any whitespace or a missing `endsolid`, counts that don't match
/// the size, and NaNs. Facet normals in the file are ignored (they're often wrong); normals are
/// computed from the winding.
enum STLReader {
    static func read(_ data: Data, options: ViewportReadOptions) throws -> ViewportMesh {
        let bytes = [UInt8](data)
        let scale = (options.unit ?? .millimeters).millimeters
        let up = options.upAxis ?? .z
        var positions: [SIMD3<Float>]
        if isBinary(bytes) {
            positions = try binary(bytes, options)
        } else {
            positions = try ascii(bytes, options)
        }
        positions = positions.map { ViewportMesh.convert($0, scale: scale, upAxis: up) }
        if !options.readsNormals {
            return ViewportMesh(parts: [welded(positions)], sourceUnit: options.unit ?? .millimeters, format: .stl)
        }
        var normals: [SIMD3<Float>] = []
        normals.reserveCapacity(positions.count)
        var kept: [SIMD3<Float>] = []
        kept.reserveCapacity(positions.count)
        for t in stride(from: 0, to: positions.count - 2, by: 3) {
            let a = positions[t], b = positions[t + 1], c = positions[t + 2]
            guard a.x.isFinite, a.y.isFinite, a.z.isFinite, b.x.isFinite, b.y.isFinite, b.z.isFinite,
                  c.x.isFinite, c.y.isFinite, c.z.isFinite else { continue }
            let n = faceNormal(a, b, c)
            kept += [a, b, c]
            normals += [n, n, n]
        }
        let part = ViewportMesh.Part(positions: kept, normals: normals, indices: (0..<UInt32(kept.count)).map { $0 })
        return ViewportMesh(parts: [part], sourceUnit: options.unit ?? .millimeters, format: .stl)
    }

    /// Finite triangles with the corners that are the same point shared, and no normals.
    static func welded(_ positions: [SIMD3<Float>]) -> ViewportMesh.Part {
        var index: [SIMD3<UInt32>: UInt32] = [:]
        var shared: [SIMD3<Float>] = [], indices: [UInt32] = []
        for t in stride(from: 0, to: positions.count - 2, by: 3) {
            let corners = [positions[t], positions[t + 1], positions[t + 2]]
            guard corners.allSatisfy({ $0.x.isFinite && $0.y.isFinite && $0.z.isFinite }) else { continue }
            for p in corners {
                // + 0 makes -0 the same point as 0.
                let key = SIMD3((p.x + 0).bitPattern, (p.y + 0).bitPattern, (p.z + 0).bitPattern)
                if let i = index[key] {
                    indices.append(i)
                } else {
                    index[key] = UInt32(shared.count)
                    indices.append(UInt32(shared.count))
                    shared.append(p)
                }
            }
        }
        return ViewportMesh.Part(positions: shared, indices: indices)
    }

    static func isBinary(_ bytes: [UInt8]) -> Bool {
        guard bytes.count >= 84 else { return false }
        var reader = ByteReader(bytes, offset: 80)
        let count = Int((try? reader.uint32()) ?? 0)
        if 84 + count * 50 == bytes.count { return true }
        // Not an exact binary size: ASCII if it reads as text starting with "solid".
        let head = String(decoding: bytes.prefix(512), as: UTF8.self).lowercased()
        let text = !bytes.prefix(512).contains(0)
        return !(text && head.trimmingCharacters(in: .whitespacesAndNewlines).hasPrefix("solid"))
    }

    static func binary(_ bytes: [UInt8], _ options: ViewportReadOptions) throws -> [SIMD3<Float>] {
        var reader = ByteReader(bytes, offset: 80)
        let stated = Int(try reader.uint32())
        let available = (bytes.count - 84) / 50
        let count = min(stated, available)
        try ViewportMesh.check(count, options)
        var positions: [SIMD3<Float>] = []
        positions.reserveCapacity(count * 3)
        for _ in 0..<count {
            try reader.skip(12)
            for _ in 0..<3 {
                positions.append(SIMD3(try reader.float32(), try reader.float32(), try reader.float32()))
            }
            try reader.skip(2)
        }
        return positions
    }

    static func ascii(_ bytes: [UInt8], _ options: ViewportReadOptions) throws -> [SIMD3<Float>] {
        let text = String(decoding: bytes, as: UTF8.self)
        var positions: [SIMD3<Float>] = []
        var tokens = text.split(whereSeparator: { $0 == " " || $0 == "\t" || $0 == "\n" || $0 == "\r" })[...]
        while let token = tokens.popFirst() {
            guard token.lowercased() == "vertex" else { continue }
            guard tokens.count >= 3, let x = Float(tokens.popFirst()!), let y = Float(tokens.popFirst()!),
                  let z = Float(tokens.popFirst()!) else {
                throw ViewportFormatError.malformed("a vertex without three numbers")
            }
            positions.append(SIMD3(x, y, z))
            if positions.count % 3 == 0 { try ViewportMesh.check(positions.count / 3, options) }
        }
        guard !positions.isEmpty else { throw ViewportFormatError.malformed("no vertices") }
        return Array(positions.prefix(positions.count - positions.count % 3))
    }
}
