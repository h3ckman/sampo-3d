// SPDX-License-Identifier: MPL-2.0
#if canImport(Sampo3DFormatsRust)
import Foundation
import Sampo3DFormats
import Testing

private func cube(_ size: Float = 10) -> ViewportMesh {
    let p = [SIMD3<Float>(0, 0, 0), SIMD3(size, 0, 0), SIMD3(size, size, 0), SIMD3(0, size, 0),
             SIMD3(0, 0, size), SIMD3(size, 0, size), SIMD3(size, size, size), SIMD3(0, size, size)]
    let i: [UInt32] = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7]
    return ViewportMesh(parts: [.init(positions: p, indices: i)], format: .stl)
}

/// The STL and 3MF writers through the Swift API (the Rust tests carry MeshKit's "Files" cases).
@Suite struct WritersTests {
    @Test func stlRoundTripsWithTheCallersHeader() throws {
        let data = try cube().stlData(header: "solid scan")
        #expect(data.count == 84 + 12 * 50)
        #expect(!data.starts(with: Array("solid".utf8)))
        let back = try ViewportMesh(data: data, format: .stl)
        #expect(back.triangleCount == 12)
        #expect(try cube().stlData(header: "Thingforge Originals").starts(with: Array("Thingforge Originals".utf8)))
    }

    @Test func threeMFPlacesEachObjectAndCarriesItsMetadata() throws {
        let png = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
        let package = ThreeMFPackage(
            objects: [ThreeMFObject(name: "Box & lid", mesh: cube()),
                      ThreeMFObject(name: "Moved", mesh: cube(), transform: .translation([12.5, -3, 0.125]))],
            metadata: [ThreeMFMetadata(name: "Title", value: "Plate"),
                       ThreeMFMetadata(name: "tf:generator", value: #"{"id":"spacer"}"#)],
            namespaces: ["tf": "https://example.com/thingforge/2026"],
            thumbnail: png)
        let data = try package.data()
        #expect(data.starts(with: [0x50, 0x4B, 0x03, 0x04]))
        #expect(try package.data() == data, "the same input writes the same bytes")
        let back = try ViewportMesh(data: data, format: .threeMF)
        #expect(back.parts.count == 2)
        #expect(back.parts.map(\.name) == ["Box & lid", "Moved"])
        let moved = try #require(back.parts[1].bounds)
        #expect(moved.min == SIMD3(12.5, -3, 0.125))
        #expect(ThreeMFTransform(values: [1, 2, 3]) == nil)
    }

    /// A plate written here reopens as it was: one placed item per object, in order, each with
    /// its transform as written beside its mesh.
    @Test func aWrittenPlateReopensWithItsItemsAndTransforms() throws {
        let turned = try #require(ThreeMFTransform(values: [0, 1, 0, -1, 0, 0, 0, 0, 1, 12.5, -3.25, 0.125]))
        let package = ThreeMFPackage(objects: [ThreeMFObject(name: "Box", mesh: cube()),
                                               ThreeMFObject(name: "Turned", mesh: cube(), transform: turned)])
        let data = try package.data()
        let kept = try ViewportMesh(data: data, format: .threeMF, options: ViewportReadOptions(appliesBuildTransforms: false))
        let items = kept.placedItems
        let indices = items.map { $0.item.index }
        let transforms = items.map { $0.item.transform }
        let names = items.map { $0.parts.map { $0.name } }
        let unmoved = items.allSatisfy { $0.parts[0].bounds?.min == .zero && $0.parts[0].bounds?.max == SIMD3(10, 10, 10) }
        #expect(indices == [0, 1])
        #expect(transforms == [.identity, turned])
        #expect(names == [["Box"], ["Turned"]])
        #expect(unmoved)
        let placed = try ViewportMesh(data: data, format: .threeMF)
        #expect(placed.parts[1].bounds?.min == SIMD3(2.5, -3.25, 0.125))
    }

    @Test func whatA3MFCantHoldThrows() {
        let unknown = ThreeMFPackage(objects: [ThreeMFObject(name: "A", mesh: cube())],
                                     metadata: [ThreeMFMetadata(name: "generator", value: "x")])
        #expect(throws: ViewportWriteError.self) { try unknown.data() }
        let broken = ViewportMesh(parts: [.init(positions: [.zero], indices: [0, 0, 4])], format: .stl)
        #expect(throws: ViewportWriteError.self) { try broken.stlData(header: "x") }
    }
}
#endif
