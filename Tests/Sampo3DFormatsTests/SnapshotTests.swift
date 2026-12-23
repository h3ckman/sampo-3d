// SPDX-License-Identifier: MPL-2.0
import Foundation
import Testing
import Sampo3D
@testable import Sampo3DFormats

@Suite("Snapshots")
struct SnapshotTests {
    let cube = try! ViewportMesh(data: Data(contentsOf: fixture("cube-binary.stl")), format: .stl)

    @Test("The mesh fills the middle of the image; the corners stay transparent")
    func fitted() {
        let image = ViewportSnapshot.render(cube, width: 64, height: 48)
        #expect(image.width == 64 && image.height == 48 && image.pixels.count == 64 * 48 * 4)
        #expect(image[32, 24].w == 255, "opaque in the middle")
        #expect(image[0, 0] == SIMD4(0, 0, 0, 0), "transparent in the corner")
        var covered = 0
        for y in 0..<48 { for x in 0..<64 where image[x, y].w > 0 { covered += 1 } }
        #expect(covered > 64 * 48 / 10 && covered < 64 * 48 / 2, "fitted with a margin")
    }

    @Test("Lit faces differ, the part's color shows, and a background fills the rest")
    func shadingAndColor() {
        var red = cube
        red.parts[0].color = SIMD4(1, 0, 0, 1)
        var style = ViewportSnapshot.Style()
        style.background = SIMD4(0, 0, 1, 1)
        let image = ViewportSnapshot.render(red, width: 96, height: 96, style: style)
        #expect(image[0, 0] == SIMD4(0, 0, 255, 255))
        let middle = image[48, 48]
        #expect(middle.x > 100 && middle.y == 0 && middle.z == 0)
        // The top and the front face the light differently.
        let camera = ViewportCamera.home(fitting: ViewportBounds(min: .zero, max: SIMD3(10, 10, 10)),
                                         in: CGSize(width: 192, height: 192))
        let top = camera.project(SIMD3(5, 5, 10), in: CGSize(width: 192, height: 192))!.point
        let front = camera.project(SIMD3(5, 0, 3), in: CGSize(width: 192, height: 192))!.point
        #expect(image[Int(top.x / 2), Int(top.y / 2)] != image[Int(front.x / 2), Int(front.y / 2)])
    }

    @Test("Nearer surfaces hide farther ones")
    func depth() {
        // Two parts: a red square in front of a green one, seen from the front.
        func square(y: Float, _ color: SIMD4<Float>) -> ViewportMesh.Part {
            ViewportMesh.Part(positions: [SIMD3(0, y, 0), SIMD3(10, y, 0), SIMD3(10, y, 10), SIMD3(0, y, 10)],
                              indices: [0, 1, 2, 0, 2, 3], color: color)
        }
        let camera = ViewportCamera(target: SIMD3(5, 5, 5), yaw: 0, pitch: 0, distance: 60)
        let image = ViewportSnapshot.render([.init(square(y: 10, SIMD4(0, 1, 0, 1))), .init(square(y: 0, SIMD4(1, 0, 0, 1)))],
                                            width: 32, height: 32, camera: camera)
        #expect(image[16, 16].x > 0 && image[16, 16].y == 0, "red, in front")
    }

    @Test("Drawn in strips, the image is the same; one sample a pixel still draws the mesh")
    func stripsAndSampling() {
        var two = cube
        two.parts.append(cube.parts[0])
        two.parts[1].positions = two.parts[1].positions.map { $0 + SIMD3(4, 6, 3) }
        two.parts[1].color = SIMD4(0.9, 0.3, 0.1, 1)
        let whole = ViewportSnapshot.render(two, width: 61, height: 47)
        for rows in [1, 7, 46, 47, 100] {
            #expect(ViewportSnapshot.render(two, width: 61, height: 47, rowsPerStrip: rows) == whole, "\(rows) rows")
        }
        let single = ViewportSnapshot.render(two, width: 61, height: 47, sampling: .single)
        #expect(single.width == 61 && single.height == 47)
        #expect(single[30, 23].w == 255 && single[0, 0] == SIMD4(0, 0, 0, 0))
        #expect(ViewportSnapshot.render(two, width: 61, height: 47, sampling: .single, rowsPerStrip: 5) == single)
        #expect(single != whole, "edges aren't smoothed")
    }

    @Test("The drawing buffers: 80 bytes a pixel at 2×2, 20 at one sample, one strip's worth in strips")
    func workingBytes() {
        let image = 1200 * 1200 * 4
        #expect(ViewportSnapshot.workingBytes(width: 1200, height: 1200) == 1200 * 1200 * 80 + image)
        #expect(ViewportSnapshot.workingBytes(width: 1200, height: 1200, sampling: .single) == 1200 * 1200 * 20 + image)
        #expect(ViewportSnapshot.workingBytes(width: 1200, height: 1200, rowsPerStrip: 64) == 1200 * 64 * 80 + image)
        #expect(ViewportSnapshot.workingBytes(width: 1200, height: 1200, rowsPerStrip: 5_000)
                == ViewportSnapshot.workingBytes(width: 1200, height: 1200))
    }

    @Test("An empty mesh gives the background")
    func empty() {
        let image = ViewportSnapshot.render([], width: 4, height: 4)
        #expect(image.pixels.allSatisfy { $0 == 0 })
    }
}

@Suite("USDZ export")
struct USDZExportTests {
    @Test("A cube goes out as USDZ in meters, Y up, and comes back the same size", .enabled(if: canReadUSD))
    func roundTrip() throws {
        let cube = try ViewportMesh(data: Data(contentsOf: fixture("cube-binary.stl")), format: .stl)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sampo3d-\(UUID()).usdz")
        defer { try? FileManager.default.removeItem(at: url) }
        try cube.writeUSDZ(to: url)
        let back = try ViewportMesh(contentsOf: url)
        #expect(back.triangleCount == 12)
        let size = back.bounds!.max - back.bounds!.min
        #expect(abs(size.x - 10) < 0.01 && abs(size.y - 10) < 0.01 && abs(size.z - 10) < 0.01)
    }

    @Test("Apple's usdchecker accepts the file for ARKit", .enabled(if: FileManager.default.isExecutableFile(atPath: "/usr/bin/usdchecker")))
    func arkit() throws {
        #if os(macOS)
        let cube = try ViewportMesh(data: Data(contentsOf: fixture("cube-binary.stl")), format: .stl)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sampo3d-\(UUID()).usdz")
        defer { try? FileManager.default.removeItem(at: url) }
        try cube.writeUSDZ(to: url)
        // Starting a process now and then fails with EFAULT while other tests run in parallel
        // (Foundation's spawn, not the file); a fresh process on a second try starts.
        var started: (Process, Pipe)?
        for attempt in 1...3 where started == nil {
            let checker = Process()
            checker.executableURL = URL(fileURLWithPath: "/usr/bin/usdchecker")
            checker.arguments = ["--arkit", url.path]
            let output = Pipe()
            checker.standardOutput = output
            checker.standardError = output
            do {
                try checker.run()
                started = (checker, output)
            } catch let error as NSError where error.domain == NSPOSIXErrorDomain && error.code == Int(EFAULT) && attempt < 3 {
                continue
            }
        }
        let (checker, output) = try #require(started)
        let report = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        checker.waitUntilExit()
        #expect(checker.terminationStatus == 0, "usdchecker: \(report)")
        #endif
    }

    @Test("The stage is meters, Y up, with a mesh and a preview surface per part")
    func stage() throws {
        let cube = try ViewportMesh(data: Data(contentsOf: fixture("cube-binary.stl")), format: .stl)
        let text = try ViewportMesh.usda(cube.parts.map { ($0, { $0 }) })
        #expect(text.contains("metersPerUnit = 1") && text.contains("upAxis = \"Y\""))
        #expect(text.contains("def Mesh \"Part0\"") && text.contains("UsdPreviewSurface"))
        #expect(text.contains("(0.01, 0.01, -0.01)") || text.contains("(0.010000001, 0.010000001, -0.010000001)"))
    }

    @Test("Part names become USD identifiers")
    func names() {
        #expect(ViewportMesh.usdName("Left arm (v2)", 0) == "Left_arm__v2_")
        #expect(ViewportMesh.usdName("3DBenchy", 4) == "Part43DBenchy")
        #expect(ViewportMesh.usdName(nil, 2) == "Part2")
    }
}

@Suite("USDZ packages")
struct USDZPackageTests {
    @Test("Stored entries whose data starts on 64-byte boundaries, with the right CRC")
    func package() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sampo3d-\(UUID()).usdz")
        defer { try? FileManager.default.removeItem(at: url) }
        let payload = Data((0..<1000).map { UInt8($0 % 251) })
        try USDZPackage.write([("model.usdc", payload), ("texture.png", Data([1, 2, 3]))], to: url)
        let bytes = [UInt8](try Data(contentsOf: url))
        let archive = try ZipArchive(Data(bytes))
        #expect(try archive.file("model.usdc") == [UInt8](payload))
        #expect(try archive.file("texture.png") == [1, 2, 3])
        for entry in archive.entries.values {
            let nameLength = Int(bytes[entry.localHeaderOffset + 26]) | Int(bytes[entry.localHeaderOffset + 27]) << 8
            let extraLength = Int(bytes[entry.localHeaderOffset + 28]) | Int(bytes[entry.localHeaderOffset + 29]) << 8
            #expect((entry.localHeaderOffset + 30 + nameLength + extraLength) % 64 == 0, "\(entry.name) is aligned")
            #expect(entry.method == 0)
        }
        #expect(USDZPackage.crc32(Data("123456789".utf8)) == 0xCBF4_3926)
    }
}
