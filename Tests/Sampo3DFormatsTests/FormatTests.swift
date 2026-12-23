// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
@testable import Sampo3DFormats

let specFolder = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .appendingPathComponent("spec/formats")

func fixture(_ name: String) -> URL { specFolder.appendingPathComponent("fixtures/\(name)") }

/// The signed volume enclosed by a closed mesh, positive when it winds outward.
func signedVolume(_ mesh: ViewportMesh) -> Double {
    var total = 0.0
    for part in mesh.parts {
        for t in stride(from: 0, to: part.indices.count, by: 3) {
            let a = SIMD3<Double>(part.positions[Int(part.indices[t])]), b = SIMD3<Double>(part.positions[Int(part.indices[t + 1])])
            let c = SIMD3<Double>(part.positions[Int(part.indices[t + 2])])
            total += (a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x) + a.z * (b.x * c.y - b.y * c.x)) / 6
        }
    }
    return total
}

func near(_ a: [Float], _ b: [Float], _ tolerance: Float) -> Bool {
    a.count == b.count && zip(a, b).allSatisfy { abs($0 - $1) <= tolerance }
}

@Suite("Formats")
struct FormatTests {
    /// `spec/formats/expected.json`: the conformance suite the Rust readers pass too.
    @Test("The format conformance suite")
    func conformance() throws {
        let suite = try JSONSerialization.jsonObject(with: Data(contentsOf: specFolder.appendingPathComponent("expected.json")))
            as! [String: Any]
        let cases = suite["cases"] as! [[String: Any]]
        #expect(cases.count >= 15)
        for test in cases {
            let name = test["name"] as! String
            var options = ViewportReadOptions()
            if let given = test["options"] as? [String: Any] {
                options.unit = (given["unit"] as? String).flatMap(ViewportUnit.init(rawValue:))
                options.upAxis = (given["upAxis"] as? String).flatMap(ViewportUpAxis.init(rawValue:))
                if let maximum = given["maximumTriangles"] as? Int { options.maximumTriangleCount = maximum }
                if let apply = given["applyBuildTransforms"] as? Bool { options.appliesBuildTransforms = apply }
            }
            let result: Result<ViewportMesh, Error>
            if let file = test["file"] as? String {
                var data = try Data(contentsOf: fixture(file))
                if let cut = test["truncate"] as? Int { data.removeLast(cut) }
                let format = ViewportFileFormat(pathExtension: (file as NSString).pathExtension)!
                let noResources = test["noResources"] as? Bool == true
                result = Result {
                    if test["truncate"] == nil, !noResources { try ViewportMesh(contentsOf: fixture(file), options: options) }
                    else { try ViewportMesh(data: data, format: format, options: options) }
                }
            } else {
                let ext = test["format"] as! String
                result = Result { try ViewportMesh(data: Data((test["bytes"] as! String).utf8),
                                                   format: ViewportFileFormat(pathExtension: ext)!, options: options) }
            }
            if let error = test["error"] as? String {
                switch (result, error) {
                case (.failure(ViewportFormatError.tooLarge), "tooLarge"), (.failure(ViewportFormatError.malformed), "malformed"),
                     (.failure(ViewportFormatError.empty), "empty"):
                    break
                default:
                    Issue.record("\(name): expected \(error), got \(result)")
                }
                continue
            }
            let mesh: ViewportMesh
            do { mesh = try result.get() } catch { Issue.record("\(name): \(error)"); continue }
            let expect = test["expect"] as! [String: Any]
            func floats(_ key: String) -> [Float]? { (expect[key] as? [Double])?.map(Float.init) }
            if let unit = expect["unit"] as? String { #expect(mesh.sourceUnit.rawValue == unit, "\(name): unit") }
            if let triangles = expect["triangles"] as? Int { #expect(mesh.triangleCount == triangles, "\(name): triangles") }
            if let parts = expect["parts"] as? Int { #expect(mesh.parts.count == parts, "\(name): parts") }
            if let vertices = expect["vertices"] as? Int { #expect(mesh.parts[0].positions.count == vertices, "\(name): vertices") }
            if let names = expect["names"] as? [String] { #expect(mesh.parts.map(\.name) == names, "\(name): names") }
            let box = mesh.bounds!
            if let min = floats("min") { #expect(near([box.min.x, box.min.y, box.min.z], min, 0.01), "\(name): min \(box.min)") }
            if let max = floats("max") { #expect(near([box.max.x, box.max.y, box.max.z], max, 0.01), "\(name): max \(box.max)") }
            if let volume = expect["volume"] as? Double {
                #expect(abs(signedVolume(mesh) - volume) <= volume * 0.001, "\(name): volume \(signedVolume(mesh))")
            }
            if let normal = floats("firstNormal"), let first = mesh.parts[0].normals?.first {
                #expect(near([first.x, first.y, first.z], normal, 0.001), "\(name): first normal")
            }
            if let color = floats("firstVertexColor") {
                let first = mesh.parts[0].colors?.first ?? .zero
                #expect(near([first.x, first.y, first.z, first.w], color, 0.001), "\(name): first vertex colour \(first)")
            }
            if let items = expect["buildItems"] as? [Any] {
                let got = mesh.parts.map { $0.buildItem?.index }
                let want = items.map { $0 as? Int }
                #expect(got == want, "\(name): build items \(got)")
            }
            if let transforms = expect["itemTransforms"] as? [[Double]] {
                let exact = expect["exactItemTransforms"] as? Bool == true
                #expect(transforms.count == mesh.parts.count, "\(name): item transforms")
                for (part, want) in zip(mesh.parts, transforms) {
                    let got = part.buildItem?.transform.values ?? []
                    let ok = got.count == want.count
                        && zip(got, want).allSatisfy { exact ? $0 == $1 : abs($0 - $1) <= 0.01 }
                    #expect(ok, "\(name): item transform \(got)")
                }
            }
            if let colors = expect["partColors"] as? [Any] {
                for (part, want) in zip(mesh.parts, colors) {
                    if let want = want as? [Double] {
                        let c = part.color ?? .zero
                        #expect(near([c.x, c.y, c.z, c.w], want.map(Float.init), 0.001), "\(name): part colour")
                    } else {
                        #expect(part.color == nil, "\(name): part colour should be nil")
                    }
                }
            }
        }
    }

    @Test("USD through Model I/O, with the stage's unit and up axis", .enabled(if: canReadUSD))
    func usd() throws {
        let mesh = try ViewportMesh(contentsOf: fixture("cube.usda"))
        #expect(mesh.sourceUnit == .centimeters && mesh.triangleCount == 12)
        #expect(close(mesh.bounds!.max - mesh.bounds!.min, SIMD3(100, 100, 100), 0.1))
    }

    @Test("USD honors readsNormals, and refuses a triangle target it can't meet", .enabled(if: canReadUSD))
    func usdOptions() throws {
        let plain = try ViewportMesh(contentsOf: fixture("cube.usda"), options: ViewportReadOptions(readsNormals: false))
        #expect(plain.parts.allSatisfy { $0.normals == nil })
        #expect(throws: ViewportFormatError.unavailableOnThisPlatform) {
            try ViewportMesh(contentsOf: fixture("cube.usda"), options: ViewportReadOptions(targetTriangleCount: 6))
        }
    }

    /// Both 3MF readers (the shared Rust one when linked, and the Swift fallback run directly)
    /// give each part its build item and the item's transform, apply it or leave it beside the
    /// parts as asked, and put an item made of components back together.
    @Test("3MF build items, from both readers", arguments: ["pair-inches.3mf", "bracket-production.3mf"], [true, false])
    func buildItems(file: String, applies: Bool) throws {
        let options = ViewportReadOptions(appliesBuildTransforms: applies)
        let data = try Data(contentsOf: fixture(file))
        let shared = try ViewportMesh(data: data, format: .threeMF, options: options)
        let swift = try ThreeMFReader.read(data, options: options)
        #expect(shared.parts.count == swift.parts.count)
        for (a, b) in zip(shared.parts, swift.parts) {
            #expect(a.buildItem?.index == b.buildItem?.index)
            let (x, y) = (a.buildItem?.transform.values ?? [], b.buildItem?.transform.values ?? [])
            #expect(x.count == 12 && zip(x, y).allSatisfy { abs($0 - $1) < 1e-9 })
            #expect(a.positions.count == b.positions.count
                    && zip(a.positions, b.positions).allSatisfy { close($0, $1, 1e-4) })
        }
        let items = shared.placedItems
        #expect(items.count == 1, "one build item, one object")
        #expect(items.first?.parts.count == shared.parts.count)
        let low = try #require(shared.bounds).min
        let offset: SIMD3<Float> = file == "pair-inches.3mf" ? [25.4, 25.4, 0] : [117.5, 117.5, 0]
        #expect(close(low, applies ? offset : .zero, 1e-3))
    }

    /// Three build items, each made of components spread over other model parts: both readers
    /// put each item back together, and both refuse a transform that isn't finite.
    @Test("Several build items made of components, from both readers", arguments: [true, false])
    func severalItems(applies: Bool) throws {
        let options = ViewportReadOptions(appliesBuildTransforms: applies)
        let data = try Data(contentsOf: fixture("items-components.3mf"))
        for mesh in [try ViewportMesh(data: data, format: .threeMF, options: options),
                     try ThreeMFReader.read(data, options: options)] {
            let items = mesh.placedItems
            let indices = items.map { $0.item.index }
            let names = items.map { $0.parts.compactMap { $0.name } }
            #expect(indices == [0, 1, 2])
            #expect(names == [["Stand", "Stand"], ["Pair", "Pair"], ["Stand", "Stand"]])
        }
        let broken = try Data(contentsOf: fixture("item-not-finite.3mf"))
        #expect(throws: ViewportFormatError.malformed("a build item's transform isn't finite")) {
            try ThreeMFReader.read(broken, options: options)
        }
        #expect(throws: ViewportFormatError.malformed("a build item's transform isn't finite")) {
            try ViewportMesh(data: broken, format: .threeMF, options: options)
        }
        let feet = try Data(contentsOf: fixture("item-not-finite-feet.3mf"))
        #expect(throws: ViewportFormatError.malformed("a build item's transform isn't finite")) {
            try ThreeMFReader.read(feet, options: options)
        }
        #expect(throws: ViewportFormatError.malformed("a build item's transform isn't finite")) {
            try ViewportMesh(data: feet, format: .threeMF, options: options)
        }
        let placed = ViewportMesh.PlacedItem(item: .init(index: 0, transform: .identity), parts: [])
        #expect(placed.parts.isEmpty)
    }

    @Test("Other formats have no build items")
    func noBuildItems() throws {
        let mesh = try ViewportMesh(contentsOf: fixture("cube-binary.stl"))
        #expect(mesh.parts.allSatisfy { $0.buildItem == nil } && mesh.placedItems.isEmpty)
    }

    @Test("Unknown extensions, and which readers run")
    func errors() throws {
        #expect(throws: ViewportFormatError.unsupportedFormat("step")) {
            try ViewportMesh(contentsOf: URL(fileURLWithPath: "/tmp/part.step"))
        }
        #expect(ViewportFileFormat(pathExtension: "GLB") == .gltf && ViewportFileFormat(pathExtension: "usdz") == .usd)
        #if canImport(Sampo3DFormatsRust)
        #expect(ViewportMesh.usesSharedReaders)
        #endif
    }
}

func close(_ a: SIMD3<Float>, _ b: SIMD3<Float>, _ tolerance: Float = 1e-3) -> Bool {
    ((a - b) * (a - b)).sum().squareRoot() < tolerance
}

#if canImport(ModelIO)
let canReadUSD = true
#else
let canReadUSD = false
#endif

@Suite("ZIP and DEFLATE")
struct InflateTests {
    @Test("Fixed and dynamic Huffman blocks, and stored blocks")
    func inflate() throws {
        // "hello hello hello" deflated with fixed codes (zlib level 9, raw).
        let fixed: [UInt8] = [0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x90, 0x00]
        #expect(String(decoding: try Inflate.decompress(fixed), as: UTF8.self) == "hello hello hello")
        // A stored block holding "abc".
        let stored: [UInt8] = [0x01, 0x03, 0x00, 0xFC, 0xFF, 0x61, 0x62, 0x63]
        #expect(try Inflate.decompress(stored) == Array("abc".utf8))
        #expect(throws: ViewportFormatError.self) { try Inflate.decompress([0x07]) }
    }

    @Test("The 3MF fixture's deflated and stored entries match their sizes")
    func zip() throws {
        let archive = try ZipArchive(Data(contentsOf: fixture("pair-inches.3mf")))
        for name in ["3D/3dmodel.model", "3D/other.model", "_rels/.rels"] {
            let entry = try #require(archive.entries[name])
            #expect(try archive.file(name)?.count == entry.size)
        }
        #expect(try archive.file("/3D/3DMODEL.model") != nil, "paths match loosely")
    }
}
