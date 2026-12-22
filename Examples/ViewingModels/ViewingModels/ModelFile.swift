// SPDX-License-Identifier: MPL-2.0
import Foundation
import UniformTypeIdentifiers

/// A model the sample can open: one of the bundled files, or a file imported from Files.
struct ModelFile: Identifiable, Hashable {
    let url: URL
    var id: URL { url }
    var name: String { url.deletingPathExtension().lastPathComponent }

    /// The files bundled with the sample.
    static let bundled: [ModelFile] = ["Pair.3mf", "Cube.glb"].compactMap { name in
        Bundle.main.url(forResource: name, withExtension: nil).map(ModelFile.init)
    }

    /// Every format Sampo3DFormats reads.
    static let contentTypes: [UTType] = ["stl", "obj", "ply", "3mf", "gltf", "glb", "usd", "usda", "usdc", "usdz"]
        .compactMap { UTType(filenameExtension: $0) }

    /// Copies a file picked in Files into the app's caches: it's readable only while its
    /// security scope is open, and the reader runs later, off the main thread.
    static func importing(_ url: URL) throws -> ModelFile {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let folder = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Imported", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let copy = folder.appendingPathComponent(url.lastPathComponent)
        try? FileManager.default.removeItem(at: copy)
        try FileManager.default.copyItem(at: url, to: copy)
        return ModelFile(url: copy)
    }
}
