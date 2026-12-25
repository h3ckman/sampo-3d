// swift-tools-version: 6.4
// SPDX-License-Identifier: MPL-2.0
import Foundation
import PackageDescription

// The camera maths and gesture rules build everywhere (Linux runs their tests); the views,
// overlays and string catalog are Apple-only.
#if canImport(Darwin)
let appleResources: [Resource] = [.process("Resources")]
let appleExcludes: [String] = []
#else
let appleResources: [Resource] = []
let appleExcludes = ["Resources"]
#endif

// The RealityKit renderer and ModelViewer, on Apple platforms.
#if canImport(Darwin)
let realityKitProducts: [Product] = [.library(name: "Sampo3DRealityKit", targets: ["Sampo3DRealityKit"])]
let realityKitTargets: [Target] = [
    .target(name: "Sampo3DRealityKit", dependencies: ["Sampo3D", "Sampo3DFormats"],
            resources: [.process("Resources")]),
    .testTarget(name: "Sampo3DRealityKitTests", dependencies: ["Sampo3DRealityKit", "Sampo3D", "Sampo3DFormats"]),
]
#else
let realityKitProducts: [Product] = []
let realityKitTargets: [Target] = []
#endif

// The Rust library (rust/crates/sampo3d-ffi, VK-14): one XCFramework, Sampo3DFFI, holding
// the readers (forge D-53), the wgpu renderer (forge D-56) and the generators with the geometry
// core (forge D-61), so an app carries one copy of Rust's std.
// Its headers declare the C modules Swift imports: sampo3d_formats_ffiFFI (the readers'
// UniFFI bindings in Sampo3DFormatsRust), sampo3d_generators_ffiFFI (the generators'
// bindings in Sampo3DGeneratorsRust) and Sampo3DRenderFFI (the renderer's C API).
// It's the local build from scripts/build-ffi.sh when it exists, else the release
// rust/ffi.lock.json names. With neither (and on Linux), Sampo3DFormats reads with its Swift
// readers, and the renderer and Sampo3DGeometry are absent.
let rustFFIName = "Sampo3DFFI"

/// rust/ffi.lock.json's `binary` object: the release's version, url and checksum, or nil.
func lockedRelease() -> [String: Any]? {
    guard let data = FileManager.default.contents(atPath: Context.packageDirectory + "/rust/ffi.lock.json"),
          let file = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
    return file["binary"] as? [String: Any]
}

/// The Rust XCFramework: the local build in rust/build when it exists, else the release
/// rust/ffi.lock.json names, else nil.
func rustBinary() -> Target? {
    #if canImport(Darwin)
    let root = Context.packageDirectory + "/rust"
    if FileManager.default.fileExists(atPath: root + "/build/\(rustFFIName).xcframework") {
        return .binaryTarget(name: rustFFIName, path: "rust/build/\(rustFFIName).xcframework")
    }
    guard let release = lockedRelease(),
          let url = release["url"] as? String, let checksum = release["checksum"] as? String else { return nil }
    return .binaryTarget(name: rustFFIName, url: url, checksum: checksum)
    #else
    return nil
    #endif
}

let rustFFI = rustBinary()

/// What the Rust static library needs from the system (rustc --print native-static-libs).
func rustLinker() -> [LinkerSetting] {
    #if canImport(Darwin)
    return ["Metal", "QuartzCore", "CoreGraphics", "Foundation"].map { .linkedFramework($0) }
        + [.linkedLibrary("objc"), .linkedLibrary("iconv")]
    #else
    return []
    #endif
}

// The readers' Swift bindings, when the library is there. The library carries the renderer too,
// so what it needs from the system comes along.
func rustReaders(_ ffi: Target?) -> (targets: [Target], dependencies: [Target.Dependency]) {
    guard let binary = ffi?.name else { return ([], []) }
    return ([.target(name: "Sampo3DFormatsRust", dependencies: [.target(name: binary)], linkerSettings: rustLinker())],
            ["Sampo3DFormatsRust"])
}

let rust = rustReaders(rustFFI)

// Sampo3DRender is the renderer's Swift API for any host (the C module comes with it, for
// layers the API doesn't wrap, such as SlicerKit's G-code); Sampo3DWGPU draws a ModelScene
// with it. Every app links one copy through this package (VK-13).
func wgpuRenderer(_ ffi: Target?) -> (products: [Product], targets: [Target]) {
    #if canImport(Darwin)
    guard let binary = ffi?.name else { return ([], []) }
    return ([.library(name: "Sampo3DRender", targets: ["Sampo3DRender", binary]),
             .library(name: "Sampo3DWGPU", targets: ["Sampo3DWGPU"])],
            [.target(name: "Sampo3DRender", dependencies: [.target(name: binary)],
                     swiftSettings: rendererSwiftSettings(),
                     linkerSettings: rustLinker()),
             .testTarget(name: "Sampo3DRenderTests", dependencies: ["Sampo3DRender"],
                         swiftSettings: rendererSwiftSettings()),
             .target(name: "Sampo3DWGPU",
                     dependencies: ["Sampo3D", "Sampo3DFormats", "Sampo3DRealityKit", "Sampo3DRender",
                                    .target(name: binary)])])
    #else
    return ([], [])
    #endif
}

let wgpu = wgpuRenderer(rustFFI)

/// The version of the release rust/ffi.lock.json names, as numbers ([0, 10, 0]), or nil.
func lockedReleaseVersion() -> [Int]? {
    guard let version = lockedRelease()?["version"] as? String else { return nil }
    let parts = version.split(separator: ".").map { Int($0) }
    guard parts.count == 3, !parts.contains(nil) else { return nil }
    return parts.compactMap { $0 }
}

/// Whether the linked renderer library's C header names `symbol`. Sampo3DRender calls newer
/// parts of the renderer's C API only where it does: a local build (scripts/build-ffi.sh) is
/// read directly; for the release rust/ffi.lock.json names, which isn't on disk when the
/// manifest is read, its version is compared with the release known to name the symbol.
/// Without them, the Swift API throws rather than calling a missing symbol.
func rendererHeaderNames(_ symbol: String) -> Bool {
    #if canImport(Darwin)
    // The release whose sampo3d_render.h was read and names the symbol (0.10.0 names all
    // three; earlier releases weren't checked). A local, not a global: manifest code runs top
    // to bottom, and this is called above.
    let releaseNaming: [String: [Int]] = [
        "vkr_context_gpu_facts": [0, 10, 0],
        "vkr_context_memory_budget": [0, 10, 0],
        "vkr_context_metal_device": [0, 10, 0],
    ]
    let framework = Context.packageDirectory + "/rust/build/\(rustFFIName).xcframework"
    if FileManager.default.fileExists(atPath: framework) {
        return ["macos-arm64", "ios-arm64-simulator", "ios-arm64"].contains { slice in
            let header = "\(framework)/\(slice)/Headers/Sampo3DRenderFFI/sampo3d_render.h"
            guard let data = FileManager.default.contents(atPath: header) else { return false }
            return String(decoding: data, as: UTF8.self).contains(symbol)
        }
    }
    guard let since = releaseNaming[symbol], let locked = lockedReleaseVersion() else { return false }
    return !locked.lexicographicallyPrecedes(since)
    #else
    return false
    #endif
}

/// The renderer's newer C API, by what Sampo3DRender calls: `gpuFacts()`
/// (`vkr_context_gpu_facts`, h3ckman/sampo-3d#81), and the GPU memory budget
/// (`vkr_context_memory_budget`, `vkr_context_gpu_memory`, and `vkr_context_create`'s process
/// limit, h3ckman/sampo-3d#78), and the context's Metal device (`vkr_context_metal_device`,
/// h3ckman/sampo-3d#94).
func rendererSwiftSettings() -> [SwiftSetting] {
    [("vkr_context_gpu_facts", "SAMPO3D_RENDER_GPU_FACTS"),
     ("vkr_context_memory_budget", "SAMPO3D_RENDER_MEMORY_BUDGET"),
     ("vkr_context_metal_device", "SAMPO3D_RENDER_METAL_DEVICE")]
        .filter { rendererHeaderNames($0.0) }
        .map { .define($0.1) }
}

// Sampo3DGeometry is the generators' Swift API (parts from values, the geometry core),
// over their UniFFI bindings in Sampo3DGeneratorsRust.
func geometry(_ ffi: Target?) -> (products: [Product], targets: [Target]) {
    #if canImport(Darwin)
    guard let binary = ffi?.name else { return ([], []) }
    return ([.library(name: "Sampo3DGeometry", targets: ["Sampo3DGeometry"])],
            [.target(name: "Sampo3DGeneratorsRust", dependencies: [.target(name: binary)],
                     linkerSettings: rustLinker()),
             .target(name: "Sampo3DGeometry", dependencies: ["Sampo3DFormats", "Sampo3DGeneratorsRust"]),
             .testTarget(name: "Sampo3DGeometryTests", dependencies: ["Sampo3DGeometry", "Sampo3DFormats"])])
    #else
    return ([], [])
    #endif
}

let geometryKit = geometry(rustFFI)

// Sampo3DField is photo to 3D's shared half (a triplane or grid to a closed, printable mesh),
// over its UniFFI bindings in Sampo3DFieldRust, whose C module (sampo3d_field_ffiFFI) only a
// library built with the field feature has. Until a release carries it, that's a local build
// (scripts/build-ffi.sh): the release that does adds its own check here (h3ckman/sampo-3d#72).
func hasFieldModule() -> Bool {
    #if canImport(Darwin)
    // The slices scripts/build-ffi.sh makes (SwiftPM's manifest sandbox allows fileExists, not
    // listing a folder).
    let framework = Context.packageDirectory + "/rust/build/\(rustFFIName).xcframework"
    return ["macos-arm64", "ios-arm64-simulator", "ios-arm64"].contains {
        FileManager.default.fileExists(atPath: "\(framework)/\($0)/Headers/sampo3d_field_ffiFFI")
    }
    #else
    return false
    #endif
}

/// Photo to 3D's C calls on the host's own memory (`vkf_mesh_triplane`, h3ckman/sampo-3d#94):
/// Sampo3DField takes an MTLBuffer or MLMultiArray only where the library's headers name them.
func fieldSwiftSettings() -> [SwiftSetting] {
    #if canImport(Darwin)
    let framework = Context.packageDirectory + "/rust/build/\(rustFFIName).xcframework"
    let borrowed = ["macos-arm64", "ios-arm64-simulator", "ios-arm64"].contains { slice in
        let header = "\(framework)/\(slice)/Headers/Sampo3DFieldFFI/sampo3d_field.h"
        guard let data = FileManager.default.contents(atPath: header) else { return false }
        return String(decoding: data, as: UTF8.self).contains("vkf_mesh_triplane")
    }
    return borrowed ? [.define("SAMPO3D_FIELD_BORROWED")] : []
    #else
    return []
    #endif
}

func field(_ ffi: Target?) -> (products: [Product], targets: [Target]) {
    #if canImport(Darwin)
    guard let binary = ffi?.name, hasFieldModule() else { return ([], []) }
    return ([.library(name: "Sampo3DField", targets: ["Sampo3DField"])],
            [.target(name: "Sampo3DFieldRust", dependencies: [.target(name: binary)],
                     linkerSettings: rustLinker()),
             .target(name: "Sampo3DField",
                     dependencies: ["Sampo3DFormats", "Sampo3DFieldRust", "Sampo3DRender", .target(name: binary)],
                     swiftSettings: fieldSwiftSettings()),
             .testTarget(name: "Sampo3DFieldTests", dependencies: ["Sampo3DField", "Sampo3DFormats", "Sampo3DRender"],
                         swiftSettings: fieldSwiftSettings())])
    #else
    return ([], [])
    #endif
}

let fieldKit = field(rustFFI)

let package = Package(
    name: "Sampo3D",
    defaultLocalization: "en",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "Sampo3D", targets: ["Sampo3D"]),
        .library(name: "Sampo3DFormats", targets: ["Sampo3DFormats"]),
        .library(name: "Sampo3DLicenses", targets: ["Sampo3DLicenses"]),
    ] + realityKitProducts + wgpu.products + geometryKit.products + fieldKit.products,
    targets: [
        .target(name: "Sampo3D", exclude: appleExcludes, resources: appleResources),
        .testTarget(name: "Sampo3DTests", dependencies: ["Sampo3D"]),
        // Readers for common 3D files into a plain mesh: the Rust readers when linked, Swift
        // readers otherwise, Model I/O for USD.
        .target(name: "Sampo3DFormats", dependencies: ["Sampo3D"] + rust.dependencies),
        .testTarget(name: "Sampo3DFormatsTests", dependencies: ["Sampo3DFormats"]),
        // The license texts of the third-party things the package ships, for an app to show
        // (scripts/license-texts.py writes them).
        .target(name: "Sampo3DLicenses", resources: [.process("Resources")]),
        .testTarget(name: "Sampo3DLicensesTests", dependencies: ["Sampo3DLicenses"]),
    ] + [rustFFI].compactMap { $0 } + rust.targets + realityKitTargets + wgpu.targets + geometryKit.targets
        + fieldKit.targets
)
