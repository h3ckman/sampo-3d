// SPDX-License-Identifier: MPL-2.0
import Foundation

extension ViewportMesh {
    /// Every part as one mesh: x, y, z per position and three indices per triangle, each part's
    /// indices shifted past the parts before it. For the core's tools and writers.
    package var joined: (positions: [Float], indices: [UInt32]) {
        var positions: [Float] = []
        var indices: [UInt32] = []
        positions.reserveCapacity(parts.reduce(0) { $0 + $1.positions.count * 3 })
        indices.reserveCapacity(parts.reduce(0) { $0 + $1.indices.count })
        for part in parts {
            let base = UInt32(clamping: positions.count / 3)
            for p in part.positions {
                positions.append(p.x)
                positions.append(p.y)
                positions.append(p.z)
            }
            indices += part.indices.map { $0 &+ base }
        }
        return (positions, indices)
    }
}

#if canImport(Sampo3DFormatsRust)
import Sampo3DFormatsRust

/// Why a mesh couldn't be written.
public enum ViewportWriteError: Error, Hashable, Sendable {
    /// The indices don't make triangles of the positions.
    case badIndices(String)
    /// More triangles than the format holds.
    case tooLarge(triangles: Int)
    /// The input breaks a rule of the format: an unknown metadata name, a thumbnail that isn't
    /// a PNG, a number that isn't finite.
    case invalid(String)
    /// The zip archive couldn't be written.
    case archive(String)

    static func from(_ error: FfiWriteError) -> ViewportWriteError {
        switch error {
        case .BadIndices(let reason): .badIndices(reason)
        case .TooLarge(let triangles): .tooLarge(triangles: Int(clamping: triangles))
        case .Invalid(let reason): .invalid(reason)
        case .Archive(let reason): .archive(reason)
        }
    }
}

extension ViewportMesh {
    /// Binary STL of every part together: millimeters (STL has no units; slicers assume them),
    /// facet normals from the winding, and `header` as the 80-byte header, cut at a character
    /// boundary. A header starting "solid", which some readers take for ASCII, is written after
    /// "binary ". Written by the shared Rust writer.
    public func stlData(header: String) throws -> Data {
        let (positions, indices) = joined
        do {
            return Data(try writeStl(positions: positions, indices: indices, header: header))
        } catch let error as FfiWriteError {
            throw ViewportWriteError.from(error)
        }
    }
}

/// Where a 3MF build item places its object: twelve numbers, a row-major 4×3 matrix that takes
/// points as row vectors (`[x y z 1] · M`), so the translation is the last three.
public struct ThreeMFTransform: Hashable, Sendable {
    public let values: [Double]

    /// The transform of these twelve numbers; nil unless there are twelve, all finite.
    public init?(values: [Double]) {
        guard values.count == 12, values.allSatisfy(\.isFinite) else { return nil }
        self.values = values
    }

    private init(unchecked values: [Double]) { self.values = values }

    /// In place.
    public static let identity = ThreeMFTransform(unchecked: [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0])

    /// Moved by `offset` millimeters.
    public static func translation(_ offset: SIMD3<Double>) -> ThreeMFTransform {
        ThreeMFTransform(unchecked: [1, 0, 0, 0, 1, 0, 0, 0, 1, offset.x, offset.y, offset.z])
    }
}

/// One object of a 3MF: its mesh in its own coordinates (millimeters) and where the build
/// places it. Its parts are written as one mesh.
public struct ThreeMFObject: Hashable, Sendable {
    public var name: String
    public var mesh: ViewportMesh
    public var transform: ThreeMFTransform

    public init(name: String, mesh: ViewportMesh, transform: ThreeMFTransform = .identity) {
        self.name = name
        self.mesh = mesh
        self.transform = transform
    }
}

/// A metadata entry of a 3MF's model.
public struct ThreeMFMetadata: Hashable, Sendable {
    /// One of the names 3MF's core specification gives (`Title`, `Designer`, `Description`,
    /// `Copyright`, `LicenseTerms`, `Rating`, `CreationDate`, `ModificationDate`,
    /// `Application`), or `prefix:name` with the prefix among the package's ``ThreeMFPackage/namespaces``.
    public var name: String
    public var value: String

    public init(name: String, value: String) {
        self.name = name
        self.value = value
    }
}

/// A 3MF package of several objects, each placed by its own build item, in millimeters, with
/// the caller's metadata and an optional thumbnail: a plate of parts, a made model with its
/// record, or a printable scan with its provenance. Written by the shared Rust writer, entries
/// deflated, so the same input writes the same bytes; it reads back with
/// ``ViewportMesh/init(data:format:options:)``.
///
/// ```swift
/// let package = ThreeMFPackage(
///     objects: [ThreeMFObject(name: "Box", mesh: box),
///               ThreeMFObject(name: "Lid", mesh: lid, transform: .translation([74, 0, 0]))],
///     metadata: [ThreeMFMetadata(name: "Title", value: "Box with Lid")])
/// try package.data().write(to: url)
/// ```
public struct ThreeMFPackage: Hashable, Sendable {
    public var objects: [ThreeMFObject]
    public var metadata: [ThreeMFMetadata]
    /// XML namespaces for metadata names: prefix to URI.
    public var namespaces: [String: String]
    /// A PNG, shown by file browsers and slicers.
    public var thumbnail: Data?

    public init(objects: [ThreeMFObject], metadata: [ThreeMFMetadata] = [], namespaces: [String: String] = [:],
                thumbnail: Data? = nil) {
        self.objects = objects
        self.metadata = metadata
        self.namespaces = namespaces
        self.thumbnail = thumbnail
    }

    /// The package's bytes.
    public func data() throws -> Data {
        let package = FfiThreeMfPackage(
            objects: objects.map { object in
                let (positions, indices) = object.mesh.joined
                return FfiThreeMfObject(name: object.name, positions: positions, indices: indices,
                                        transform: object.transform.values)
            },
            metadata: metadata.map { FfiThreeMfMetadata(name: $0.name, value: $0.value) },
            namespaces: namespaces.sorted { $0.key < $1.key }.map { FfiThreeMfNamespace(prefix: $0.key, uri: $0.value) },
            thumbnail: thumbnail)
        do {
            return Data(try write3mf(package: package))
        } catch let error as FfiWriteError {
            throw ViewportWriteError.from(error)
        }
    }
}
#endif
