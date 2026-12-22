// SPDX-License-Identifier: MPL-2.0
import Foundation
#if canImport(FoundationXML)
import FoundationXML
#endif

/// 3MF: the core specification (the model's unit, meshes, components, build items with their
/// transforms), base materials and color groups for colors, and the Production extension's
/// `p:path` references to objects in other model parts of the package. Z up, as the
/// specification says; the unit comes from the model unless the options override it.
enum ThreeMFReader {
    struct Triangle { var v: (Int, Int, Int); var color: SIMD4<Float>? }
    struct Component { var objectID: String; var path: String?; var transform: Transform }
    struct Object {
        var name: String?
        var vertices: [SIMD3<Float>] = []
        var triangles: [Triangle] = []
        var components: [Component] = []
        var color: SIMD4<Float>?
    }
    struct Model {
        var unit: ViewportUnit = .millimeters
        var objects: [String: Object] = [:]
        var items: [Component] = []
        /// Each item's transform as written, in `Double`, for ``ViewportMesh/BuildItem``.
        var itemTransforms: [[Double]] = []
    }

    /// A transform's twelve numbers as written; identity when there's none.
    /// Read once: the `Float` transform the positions use is made from these.
    static func exactTransform(_ text: String?) throws -> [Double] {
        guard let text else { return ThreeMFTransform.identity.values }
        let values = text.split(whereSeparator: { $0 == " " || $0 == "\t" || $0 == "\n" }).compactMap { Double($0) }
        guard values.count == 12 else { throw ViewportFormatError.malformed("a transform without 12 numbers") }
        // Finite in Double and in the Float the positions are moved in.
        guard values.allSatisfy({ $0.isFinite && Float($0).isFinite }) else {
            throw ViewportFormatError.malformed("a build item's transform isn't finite")
        }
        return values
    }

    /// A 3MF affine transform (row vectors: p′ = p · M).
    struct Transform {
        var m: [Float] = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]
        static let identity = Transform()

        init() {}
        init(_ text: String?) throws {
            guard let text else { return }
            let values = text.split(whereSeparator: { $0 == " " || $0 == "\t" || $0 == "\n" }).compactMap { Float($0) }
            guard values.count == 12 else { throw ViewportFormatError.malformed("a transform without 12 numbers") }
            m = values
        }

        func apply(_ p: SIMD3<Float>) -> SIMD3<Float> {
            SIMD3(p.x * m[0] + p.y * m[3] + p.z * m[6] + m[9],
                  p.x * m[1] + p.y * m[4] + p.z * m[7] + m[10],
                  p.x * m[2] + p.y * m[5] + p.z * m[8] + m[11])
        }

        /// `self` then `outer`.
        func then(_ outer: Transform) -> Transform {
            var result = Transform()
            for row in 0..<4 {
                for column in 0..<3 {
                    var value: Float = row == 3 ? outer.m[9 + column] : 0
                    for k in 0..<3 {
                        let left = m[row * 3 + k]
                        value += left * outer.m[k * 3 + column]
                    }
                    result.m[row * 3 + column] = value
                }
            }
            return result
        }

        var flipsWinding: Bool {
            let det = m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6])
            return det < 0
        }
    }

    static func read(_ data: Data, options: ViewportReadOptions) throws -> ViewportMesh {
        let archive = try ZipArchive(data)
        var root = "/3D/3dmodel.model"
        if let rels = try archive.file("_rels/.rels") {
            let parsed = try XMLTree.parse(rels)
            if let target = parsed.descendants("Relationship").first(where: {
                ($0.attributes["Type"] ?? "").hasSuffix("/3dmodel")
            })?.attributes["Target"] {
                root = target
            }
        }
        var models: [String: Model] = [:]
        func model(_ path: String) throws -> Model {
            let key = path.hasPrefix("/") ? path : "/" + path
            if let cached = models[key] { return cached }
            guard let bytes = try archive.file(key) else { throw ViewportFormatError.malformed("no model part at \(key)") }
            let parsed = try parseModel(XMLTree.parse(bytes))
            models[key] = parsed
            return parsed
        }
        let main = try model(root)
        let unit = options.unit ?? main.unit
        let scale = unit.millimeters
        var parts: [ViewportMesh.Part] = []
        var triangles = 0
        var currentItem: ViewportMesh.BuildItem?

        func emit(_ objectID: String, in path: String, transform: Transform, depth: Int, name: String?) throws {
            guard depth < 32 else { throw ViewportFormatError.malformed("components nested too deeply") }
            let owner = try model(path)
            guard let object = owner.objects[objectID] else { throw ViewportFormatError.malformed("no object \(objectID)") }
            for component in object.components {
                try emit(component.objectID, in: component.path ?? path, transform: component.transform.then(transform),
                         depth: depth + 1, name: name ?? object.name)
            }
            guard !object.triangles.isEmpty else { return }
            triangles += object.triangles.count
            try ViewportMesh.check(triangles, options)
            let flips = transform.flipsWinding
            var positions: [SIMD3<Float>] = []
            var normals: [SIMD3<Float>] = []
            var colors: [SIMD4<Float>] = []
            let hasColors = object.triangles.contains { $0.color != nil && $0.color != object.color }
            positions.reserveCapacity(object.triangles.count * 3)
            for triangle in object.triangles {
                var corners = [triangle.v.0, triangle.v.1, triangle.v.2]
                if flips { corners.swapAt(1, 2) }
                guard corners.allSatisfy({ $0 >= 0 && $0 < object.vertices.count }) else {
                    throw ViewportFormatError.malformed("a triangle index past the last vertex")
                }
                let p = corners.map { transform.apply(object.vertices[$0]) * scale }
                let n = faceNormal(p[0], p[1], p[2])
                positions += p
                normals += [n, n, n]
                if hasColors {
                    let color = triangle.color ?? object.color ?? SIMD4(1, 1, 1, 1)
                    colors += [color, color, color]
                }
            }
            parts.append(ViewportMesh.Part(name: name ?? object.name, positions: positions, normals: normals,
                                           colors: hasColors ? colors : nil,
                                           indices: (0..<UInt32(positions.count)).map { $0 },
                                           color: hasColors ? nil : object.color, buildItem: currentItem))
        }

        for (index, item) in main.items.enumerated() {
            var placed = main.itemTransforms[index]
            for k in 9..<12 { placed[k] *= unit.millimetersExactly }
            // Scaled to millimeters, still finite in the Float the positions are moved in.
            guard placed.allSatisfy({ Float($0).isFinite }), let transform = ThreeMFTransform(values: placed) else {
                throw ViewportFormatError.malformed("a build item's transform isn't finite")
            }
            currentItem = ViewportMesh.BuildItem(index: index, transform: transform)
            try emit(item.objectID, in: item.path ?? root,
                     transform: options.appliesBuildTransforms ? item.transform : .identity, depth: 0, name: nil)
        }
        return ViewportMesh(parts: parts, sourceUnit: unit, format: .threeMF)
    }

    static func parseModel(_ tree: XMLTree) throws -> Model {
        var model = Model()
        guard tree.name == "model" else { throw ViewportFormatError.malformed("no <model> element") }
        model.unit = switch tree.attributes["unit"] ?? "millimeter" {
        case "micron": .micrometers
        case "centimeter": .centimeters
        case "inch": .inches
        case "foot": .feet
        case "meter": .meters
        default: .millimeters
        }
        var palettes: [String: [SIMD4<Float>]] = [:]
        for group in tree.descendants("basematerials") {
            palettes[group.attributes["id"] ?? ""] = group.children.filter { $0.name == "base" }.map {
                color($0.attributes["displaycolor"]) ?? SIMD4(0.8, 0.8, 0.8, 1)
            }
        }
        for group in tree.descendants("colorgroup") {
            palettes[group.attributes["id"] ?? ""] = group.children.filter { $0.name == "color" }.map {
                color($0.attributes["color"]) ?? SIMD4(0.8, 0.8, 0.8, 1)
            }
        }
        for element in tree.descendants("object") {
            guard let id = element.attributes["id"] else { continue }
            var object = Object(name: element.attributes["name"])
            let pid = element.attributes["pid"]
            let pindex = Int(element.attributes["pindex"] ?? "0") ?? 0
            if let pid, let palette = palettes[pid], pindex < palette.count { object.color = palette[pindex] }
            if let mesh = element.children.first(where: { $0.name == "mesh" }) {
                for vertex in mesh.descendants("vertex") {
                    guard let x = Float(vertex.attributes["x"] ?? ""), let y = Float(vertex.attributes["y"] ?? ""),
                          let z = Float(vertex.attributes["z"] ?? "") else {
                        throw ViewportFormatError.malformed("a vertex without x, y and z")
                    }
                    object.vertices.append(SIMD3(x, y, z))
                }
                for triangle in mesh.descendants("triangle") {
                    guard let v1 = Int(triangle.attributes["v1"] ?? ""), let v2 = Int(triangle.attributes["v2"] ?? ""),
                          let v3 = Int(triangle.attributes["v3"] ?? "") else {
                        throw ViewportFormatError.malformed("a triangle without v1, v2 and v3")
                    }
                    var color: SIMD4<Float>?
                    if let p1 = Int(triangle.attributes["p1"] ?? ""),
                       let palette = palettes[triangle.attributes["pid"] ?? pid ?? ""], p1 < palette.count {
                        color = palette[p1]
                    }
                    object.triangles.append(Triangle(v: (v1, v2, v3), color: color))
                }
            }
            for component in element.descendants("component") {
                guard let objectID = component.attributes["objectid"] else { continue }
                object.components.append(Component(objectID: objectID, path: component.attributes["path"],
                                                   transform: try Transform(component.attributes["transform"])))
            }
            model.objects[id] = object
        }
        for item in tree.descendants("item") {
            guard let objectID = item.attributes["objectid"] else { continue }
            let exact = try exactTransform(item.attributes["transform"])
            var transform = Transform()
            transform.m = exact.map { Float($0) }
            model.items.append(Component(objectID: objectID, path: item.attributes["path"], transform: transform))
            model.itemTransforms.append(exact)
        }
        return model
    }

    /// `#RRGGBB` or `#RRGGBBAA` (sRGB) as linear RGBA.
    static func color(_ text: String?) -> SIMD4<Float>? {
        guard let text, text.hasPrefix("#"), text.count == 7 || text.count == 9,
              let value = UInt32(text.dropFirst(), radix: 16) else { return nil }
        let hasAlpha = text.count == 9
        let r = Float((value >> (hasAlpha ? 24 : 16)) & 0xFF) / 255
        let g = Float((value >> (hasAlpha ? 16 : 8)) & 0xFF) / 255
        let b = Float((value >> (hasAlpha ? 8 : 0)) & 0xFF) / 255
        let a = hasAlpha ? Float(value & 0xFF) / 255 : 1
        return SIMD4(linearFromSRGB(r), linearFromSRGB(g), linearFromSRGB(b), a)
    }
}

/// A small XML tree with namespace prefixes dropped from element and attribute names.
final class XMLTree {
    let name: String
    let attributes: [String: String]
    var children: [XMLTree] = []

    init(name: String, attributes: [String: String]) {
        self.name = name
        self.attributes = attributes
    }

    func descendants(_ name: String) -> [XMLTree] {
        var result: [XMLTree] = []
        var stack = children.reversed() as [XMLTree]
        while let node = stack.popLast() {
            if node.name == name { result.append(node) }
            stack += node.children.reversed()
        }
        return result
    }

    static func parse(_ bytes: [UInt8]) throws -> XMLTree {
        let builder = Builder()
        let parser = XMLParser(data: Data(bytes))
        parser.delegate = builder
        guard parser.parse(), let root = builder.root else {
            throw ViewportFormatError.malformed("XML: \(parser.parserError?.localizedDescription ?? "unreadable")")
        }
        return root
    }

    private final class Builder: NSObject, XMLParserDelegate {
        var root: XMLTree?
        var stack: [XMLTree] = []

        static func local(_ name: String) -> String {
            name.split(separator: ":").last.map(String.init) ?? name
        }

        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?,
                    qualifiedName: String?, attributes: [String: String] = [:]) {
            var local: [String: String] = [:]
            for (key, value) in attributes { local[Self.local(key)] = value }
            let node = XMLTree(name: Self.local(elementName), attributes: local)
            if let parent = stack.last { parent.children.append(node) } else { root = node }
            stack.append(node)
        }

        func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName: String?) {
            _ = stack.popLast()
        }
    }
}
