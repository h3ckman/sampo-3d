// SPDX-License-Identifier: MPL-2.0
import Foundation

/// A generator's values: setting id to value, the same object the form, the AI, presets and
/// saved runs use (forge `spec/generator.schema.json`).
///
/// ```swift
/// let values: GeneratorValues = ["width": 40, "label": "Screws", "rounded": true]
/// ```
public typealias GeneratorValues = [String: GeneratorValue]

/// One JSON value: a setting's value, a finding's argument, or part of a manifest.
///
/// Every number is a `Double`, as in JSON: an integer setting takes a whole number such as `3`
/// or `3.0`. Numbers that aren't finite have no JSON form, so values holding one come back as a
/// `values.not_json` finding.
public enum GeneratorValue: Hashable, Sendable {
    /// JSON's `null`.
    case null
    /// `true` or `false`.
    case bool(Bool)
    /// A number; whole numbers too.
    case number(Double)
    /// A string.
    case string(String)
    /// An array.
    case array([GeneratorValue])
    /// An object.
    case object([String: GeneratorValue])

    /// The number, when this is one.
    public var number: Double? {
        if case .number(let value) = self { value } else { nil }
    }

    /// The string, when this is one.
    public var string: String? {
        if case .string(let value) = self { value } else { nil }
    }

    /// The Boolean, when this is one.
    public var bool: Bool? {
        if case .bool(let value) = self { value } else { nil }
    }

    /// The elements, when this is an array.
    public var array: [GeneratorValue]? {
        if case .array(let value) = self { value } else { nil }
    }

    /// The members, when this is an object.
    public var object: [String: GeneratorValue]? {
        if case .object(let value) = self { value } else { nil }
    }

    /// Reads a JSON document.
    ///
    /// - Throws: `DecodingError` when `json` isn't JSON.
    public init(json: Data) throws {
        self = try JSONDecoder().decode(GeneratorValue.self, from: json)
    }

    /// The value as compact JSON text, with object keys sorted. A number that isn't finite is
    /// written as Swift prints it, which no JSON reader accepts.
    public var jsonString: String {
        var out = ""
        write(to: &out)
        return out
    }

    private func write(to out: inout String) {
        switch self {
        case .null: out += "null"
        case .bool(let value): out += value ? "true" : "false"
        case .number(let value):
            if value.isFinite, value == value.rounded(), abs(value) < 1e15 {
                out += String(Int64(value))
            } else {
                out += "\(value)"
            }
        case .string(let value): Self.writeString(value, to: &out)
        case .array(let values):
            out += "["
            for (i, value) in values.enumerated() {
                if i > 0 { out += "," }
                value.write(to: &out)
            }
            out += "]"
        case .object(let members):
            out += "{"
            for (i, key) in members.keys.sorted().enumerated() {
                if i > 0 { out += "," }
                Self.writeString(key, to: &out)
                out += ":"
                members[key]!.write(to: &out)
            }
            out += "}"
        }
    }

    private static func writeString(_ string: String, to out: inout String) {
        out += "\""
        for scalar in string.unicodeScalars {
            switch scalar {
            case "\"": out += "\\\""
            case "\\": out += "\\\\"
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            case _ where scalar.value < 0x20:
                out += "\\u" + String(repeating: "0", count: 4 - String(scalar.value, radix: 16).count)
                    + String(scalar.value, radix: 16)
            default: out.unicodeScalars.append(scalar)
            }
        }
        out += "\""
    }
}

extension GeneratorValue: Codable {
    /// Reads any JSON value.
    public init(from decoder: any Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() {
            self = .null
        } else if let value = try? container.decode(Bool.self) {
            self = .bool(value)
        } else if let value = try? container.decode(Double.self) {
            self = .number(value)
        } else if let value = try? container.decode(String.self) {
            self = .string(value)
        } else if let value = try? container.decode([GeneratorValue].self) {
            self = .array(value)
        } else {
            self = .object(try container.decode([String: GeneratorValue].self))
        }
    }

    /// Writes the value as itself, not as a tagged enum.
    public func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .null: try container.encodeNil()
        case .bool(let value): try container.encode(value)
        case .number(let value): try container.encode(value)
        case .string(let value): try container.encode(value)
        case .array(let value): try container.encode(value)
        case .object(let value): try container.encode(value)
        }
    }
}

extension GeneratorValue: ExpressibleByNilLiteral, ExpressibleByBooleanLiteral, ExpressibleByIntegerLiteral,
    ExpressibleByFloatLiteral, ExpressibleByStringLiteral, ExpressibleByArrayLiteral,
    ExpressibleByDictionaryLiteral {
    /// `nil` is `.null`.
    public init(nilLiteral: ()) { self = .null }
    /// A Boolean literal.
    public init(booleanLiteral value: Bool) { self = .bool(value) }
    /// A whole number, stored as a `Double`.
    public init(integerLiteral value: Int) { self = .number(Double(value)) }
    /// A number.
    public init(floatLiteral value: Double) { self = .number(value) }
    /// A string.
    public init(stringLiteral value: String) { self = .string(value) }
    /// An array.
    public init(arrayLiteral elements: GeneratorValue...) { self = .array(elements) }
    /// An object; a repeated key keeps its last value.
    public init(dictionaryLiteral elements: (String, GeneratorValue)...) {
        self = .object(Dictionary(elements, uniquingKeysWith: { $1 }))
    }
}
