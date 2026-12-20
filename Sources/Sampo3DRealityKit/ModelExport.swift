// SPDX-License-Identifier: MPL-2.0
#if canImport(RealityKit) && canImport(SwiftUI)
import CoreTransferable
import Foundation
import ImageIO
import UniformTypeIdentifiers
import Sampo3D
import Sampo3DFormats

/// A ``ModelScene``'s objects as placed, as a value you can hand to another thread or share.
///
/// Drawing a snapshot and writing a USDZ take time that grows with the model, so do them away
/// from the main actor: take the export on the main actor (it copies nothing), then render it
/// anywhere. As a `Transferable` it's a USDZ for AR Quick Look, or a PNG, made only when someone
/// shares it.
///
/// ```swift
/// ShareLink(item: scene.export(named: "Plate"), preview: SharePreview("Plate"))
/// ```
public struct ModelExport: Sendable {
    /// The name of the shared file, without an extension.
    public var name: String
    /// The objects, with their placements.
    public var objects: [ModelObject]

    public init(name: String, objects: [ModelObject]) {
        self.name = name
        self.objects = objects
    }

    /// A still image of the objects, from `camera` or from the view that fits them.
    public func snapshot(width: Int, height: Int, camera: ViewportCamera? = nil,
                         style: ViewportSnapshot.Style = ViewportSnapshot.Style()) -> ViewportImage {
        let items = objects.flatMap { object in
            let transform = object.transform
            return object.mesh.parts.map { ViewportSnapshot.Item($0, transform: { transform.apply($0) }) }
        }
        return ViewportSnapshot.render(items, width: width, height: height, camera: camera, style: style)
    }

    /// Writes the objects to a USDZ file for AR Quick Look (meters, Y up).
    public func writeUSDZ(to url: URL) throws {
        let items = objects.flatMap { object in
            let transform = object.transform
            return object.mesh.parts.map { (part: $0, transform: { (p: SIMD3<Float>) in transform.apply(p) }) }
        }
        try ViewportMesh.writeUSDZ(items, to: url)
    }

    /// The size of the shared PNG, in pixels on each side.
    static let pictureSize = 1024

    /// A PNG of the view that fits the objects.
    func png() throws -> Data {
        guard let image = snapshot(width: Self.pictureSize, height: Self.pictureSize).cgImage else {
            throw CocoaError(.fileWriteUnknown)
        }
        let data = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil) else {
            throw CocoaError(.fileWriteUnknown)
        }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else { throw CocoaError(.fileWriteUnknown) }
        return data as Data
    }

    /// A USDZ named after the export, in a folder of its own in the temporary folder.
    func temporaryUSDZ() throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent(name.isEmpty ? "Model" : name).appendingPathExtension("usdz")
        try writeUSDZ(to: url)
        return url
    }
}

extension ModelExport: Transferable {
    public static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(exportedContentType: .usdz) { export in
            SentTransferredFile(try export.temporaryUSDZ())
        }
        DataRepresentation(exportedContentType: .png) { export in
            try export.png()
        }
    }
}

extension ModelScene {
    /// The objects as placed now, to snapshot, write, or share away from the main actor.
    public func export(named name: String) -> ModelExport {
        ModelExport(name: name, objects: objects)
    }
}
#endif
