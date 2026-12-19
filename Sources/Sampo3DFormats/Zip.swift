// SPDX-License-Identifier: MPL-2.0
import Foundation

/// Reads the files in a ZIP archive (3MF packages), stored or deflated. Written from the
/// format's specification (PKWARE APPNOTE, RFC 1951) so it works without Apple's frameworks.
struct ZipArchive {
    struct Entry {
        var name: String
        var method: UInt16
        var compressedSize: Int
        var size: Int
        var localHeaderOffset: Int
    }

    let bytes: [UInt8]
    let entries: [String: Entry]

    init(_ data: Data) throws {
        bytes = [UInt8](data)
        // The end-of-central-directory record is in the last 65 557 bytes.
        let signature: [UInt8] = [0x50, 0x4B, 0x05, 0x06]
        var end: Int?
        var index = bytes.count - 22
        while index >= max(0, bytes.count - 65_557) {
            if bytes[index] == signature[0], Array(bytes[index..<(index + 4)]) == signature { end = index; break }
            index -= 1
        }
        guard let end else { throw ViewportFormatError.malformed("not a ZIP package") }
        var reader = ByteReader(bytes, offset: end + 10)
        let count = Int(try reader.uint16())
        try reader.skip(4)
        var offset = Int(try reader.uint32())
        var entries: [String: Entry] = [:]
        for _ in 0..<count {
            var header = ByteReader(bytes, offset: offset)
            guard try header.uint32() == 0x0201_4B50 else { throw ViewportFormatError.malformed("a damaged ZIP directory") }
            try header.skip(6)
            let method = try header.uint16()
            try header.skip(8)
            let compressed = Int(try header.uint32())
            let size = Int(try header.uint32())
            let nameLength = Int(try header.uint16())
            let extraLength = Int(try header.uint16())
            let commentLength = Int(try header.uint16())
            try header.skip(8)
            let local = Int(try header.uint32())
            guard header.offset + nameLength <= bytes.count else { throw ViewportFormatError.malformed("a damaged ZIP name") }
            let name = String(decoding: bytes[header.offset..<(header.offset + nameLength)], as: UTF8.self)
            entries[name] = Entry(name: name, method: method, compressedSize: compressed, size: size, localHeaderOffset: local)
            offset = header.offset + nameLength + extraLength + commentLength
        }
        self.entries = entries
    }

    /// The file at `path` (a leading slash is ignored, case is matched exactly then loosely).
    func file(_ path: String) throws -> [UInt8]? {
        let name = path.hasPrefix("/") ? String(path.dropFirst()) : path
        guard let entry = entries[name] ?? entries.values.first(where: { $0.name.lowercased() == name.lowercased() }) else {
            return nil
        }
        var reader = ByteReader(bytes, offset: entry.localHeaderOffset)
        guard try reader.uint32() == 0x0403_4B50 else { throw ViewportFormatError.malformed("a damaged ZIP entry") }
        try reader.skip(22)
        let nameLength = Int(try reader.uint16())
        let extraLength = Int(try reader.uint16())
        let start = reader.offset + nameLength + extraLength
        guard start + entry.compressedSize <= bytes.count else { throw ViewportFormatError.malformed("a truncated ZIP entry") }
        let raw = Array(bytes[start..<(start + entry.compressedSize)])
        switch entry.method {
        case 0: return raw
        case 8: return try Inflate.decompress(raw, expectedSize: entry.size)
        default: throw ViewportFormatError.malformed("ZIP compression method \(entry.method)")
        }
    }
}

/// DEFLATE decompression (RFC 1951): stored, fixed, and dynamic Huffman blocks.
enum Inflate {
    private struct Bits {
        let bytes: [UInt8]
        var position = 0
        var buffer: UInt32 = 0
        var count = 0

        mutating func need(_ n: Int) throws {
            while count < n {
                guard position < bytes.count else { throw ViewportFormatError.malformed("truncated compressed data") }
                buffer |= UInt32(bytes[position]) << count
                position += 1
                count += 8
            }
        }

        mutating func take(_ n: Int) throws -> Int {
            guard n > 0 else { return 0 }
            try need(n)
            let value = Int(buffer & ((1 << n) - 1))
            buffer >>= n
            count -= n
            return value
        }

        mutating func alignToByte() {
            buffer = 0
            count = 0
        }
    }

    /// A canonical Huffman code: symbol counts per length and the symbols in code order.
    private struct Huffman {
        var counts = [Int](repeating: 0, count: 16)
        var symbols: [Int] = []

        init(lengths: [Int]) throws {
            for length in lengths { counts[length] += 1 }
            counts[0] = 0
            var offsets = [Int](repeating: 0, count: 16)
            for length in 1..<16 { offsets[length] = offsets[length - 1] + counts[length - 1] }
            symbols = [Int](repeating: 0, count: lengths.count)
            for (symbol, length) in lengths.enumerated() where length != 0 {
                symbols[offsets[length]] = symbol
                offsets[length] += 1
            }
        }

        func decode(_ bits: inout Bits) throws -> Int {
            var code = 0, first = 0, index = 0
            for length in 1..<16 {
                code |= try bits.take(1)
                let count = counts[length]
                if code - count < first { return symbols[index + (code - first)] }
                index += count
                first += count
                first <<= 1
                code <<= 1
            }
            throw ViewportFormatError.malformed("a bad Huffman code")
        }
    }

    private static let lengthBase = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
                                     115, 131, 163, 195, 227, 258]
    private static let lengthExtra = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0]
    private static let distanceBase = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025,
                                       1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577]
    private static let distanceExtra = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11,
                                        12, 12, 13, 13]
    private static let codeLengthOrder = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]

    static func decompress(_ input: [UInt8], expectedSize: Int = 0) throws -> [UInt8] {
        var bits = Bits(bytes: input)
        var output: [UInt8] = []
        output.reserveCapacity(min(max(expectedSize, 0), 64 << 20))  // header sizes can't be trusted
        var last = false
        while !last {
            last = try bits.take(1) == 1
            switch try bits.take(2) {
            case 0:
                bits.alignToByte()
                var reader = ByteReader(input, offset: bits.position)
                let length = Int(try reader.uint16())
                let complement = Int(try reader.uint16())
                guard length == (~complement & 0xFFFF) else { throw ViewportFormatError.malformed("a bad stored block") }
                guard reader.offset + length <= input.count else { throw ViewportFormatError.malformed("truncated stored block") }
                output += input[reader.offset..<(reader.offset + length)]
                bits.position = reader.offset + length
            case 1:
                var lengths = [Int](repeating: 8, count: 288)
                for i in 144..<256 { lengths[i] = 9 }
                for i in 256..<280 { lengths[i] = 7 }
                try inflateBlock(&bits, &output, literals: Huffman(lengths: lengths),
                                 distances: Huffman(lengths: [Int](repeating: 5, count: 30)))
            case 2:
                let literalCount = try bits.take(5) + 257
                let distanceCount = try bits.take(5) + 1
                let codeCount = try bits.take(4) + 4
                var codeLengths = [Int](repeating: 0, count: 19)
                for i in 0..<codeCount { codeLengths[codeLengthOrder[i]] = try bits.take(3) }
                let codeLengthCode = try Huffman(lengths: codeLengths)
                var lengths: [Int] = []
                while lengths.count < literalCount + distanceCount {
                    let symbol = try codeLengthCode.decode(&bits)
                    switch symbol {
                    case 0..<16: lengths.append(symbol)
                    case 16:
                        guard let previous = lengths.last else { throw ViewportFormatError.malformed("a repeat with nothing before") }
                        lengths += [Int](repeating: previous, count: 3 + (try bits.take(2)))
                    case 17: lengths += [Int](repeating: 0, count: 3 + (try bits.take(3)))
                    default: lengths += [Int](repeating: 0, count: 11 + (try bits.take(7)))
                    }
                }
                guard lengths.count == literalCount + distanceCount else { throw ViewportFormatError.malformed("too many code lengths") }
                try inflateBlock(&bits, &output, literals: Huffman(lengths: Array(lengths[..<literalCount])),
                                 distances: Huffman(lengths: Array(lengths[literalCount...])))
            default:
                throw ViewportFormatError.malformed("a reserved block type")
            }
        }
        return output
    }

    private static func inflateBlock(_ bits: inout Bits, _ output: inout [UInt8], literals: Huffman, distances: Huffman) throws {
        while true {
            let symbol = try literals.decode(&bits)
            if symbol < 256 {
                output.append(UInt8(symbol))
            } else if symbol == 256 {
                return
            } else {
                let index = symbol - 257
                guard index < lengthBase.count else { throw ViewportFormatError.malformed("a bad length code") }
                let length = lengthBase[index] + (try bits.take(lengthExtra[index]))
                let distanceSymbol = try distances.decode(&bits)
                guard distanceSymbol < distanceBase.count else { throw ViewportFormatError.malformed("a bad distance code") }
                let distance = distanceBase[distanceSymbol] + (try bits.take(distanceExtra[distanceSymbol]))
                guard distance <= output.count else { throw ViewportFormatError.malformed("a distance past the start") }
                let start = output.count - distance
                for i in 0..<length { output.append(output[start + i]) }
            }
        }
    }
}
