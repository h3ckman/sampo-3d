// SPDX-License-Identifier: MPL-2.0
import Foundation
import Sampo3DFieldRust
import Sampo3DFormats

/// A triplane from a photo-to-3D model: three feature planes standing at right angles that
/// describe one object's shape (TripoSR: 3 × 40 × 64 × 64).
public enum PhotoTriplane: Sendable {
    /// A `sampo3d-triplane` manifest (`spec/formats/triplane.schema.json`), with the safetensors
    /// sidecar it names beside it.
    case file(URL)
    /// The numbers, laid out `[3, channels, rows, columns]`, as the model's platform layer hands
    /// them over, with TripoSR's planes ((x, y), (x, z), (y, z)) over −radius..radius.
    case values([Float], channels: Int, rows: Int, columns: Int, radius: Float = 0.87)
}

/// Which decoder turns a triplane into a density grid.
public enum PhotoDecoderChoice: Sendable, Hashable {
    /// The GPU (16-bit where it can), or the CPU where there's no usable GPU;
    /// ``PhotoMeshReport/decoder`` says which ran.
    case automatic
    /// The GPU at 32 bits; an error where there's none.
    case gpu
    /// The GPU at 16 bits; an error where it can't.
    case gpuHalf
    /// The CPU reference: the slowest, and the source of truth for the GPU.
    case cpu
}

/// How to mesh a triplane or grid and make it printable.
public struct PhotoMeshOptions: Sendable, Hashable {
    /// The printed height, in millimeters.
    public var heightMM: Double
    /// Grid points per side; nil for the decoder's own (TripoSR: 256). Ignored for a grid.
    public var resolution: Int?
    /// The density at the surface; nil for the decoder's or the grid's own (TripoSR: 25).
    public var isoLevel: Float?
    /// Cut a flat base at the mesh's lowest flat region (else 1 % up).
    public var flatBase: Bool
    /// Which decoder runs. Ignored for a grid.
    public var decoder: PhotoDecoderChoice
    /// The most memory the decode may take, in bytes, checked before anything is allocated; nil
    /// for no limit. Set it from what the device can spare (`os_proc_available_memory`, less a
    /// margin): Sampo3D knows no device's numbers.
    public var memoryBudget: Int?

    /// Options with the decoder's own resolution and iso level unless given; resolutions run
    /// from 2 to 512.
    public init(heightMM: Double, resolution: Int? = nil, isoLevel: Float? = nil, flatBase: Bool = true,
                decoder: PhotoDecoderChoice = .automatic, memoryBudget: Int? = nil) {
        self.heightMM = heightMM
        self.resolution = resolution
        self.isoLevel = isoLevel
        self.flatBase = flatBase
        self.decoder = decoder
        self.memoryBudget = memoryBudget
    }
}

/// What made a printable mesh, and how long each step took.
public struct PhotoMeshReport: Sendable, Hashable {
    /// Closed, manifold and consistently oriented: a solid a slicer can fill.
    public var isClosed: Bool
    /// Triangles in the mesh.
    public var triangleCount: Int
    /// The mesh's bounds in millimeters, Z up, centered on the bed's origin and standing on Z = 0.
    public var boundsMin: SIMD3<Float>
    /// The far corner of ``boundsMin``'s box.
    public var boundsMax: SIMD3<Float>
    /// Triangles the surface extraction made, before repair and the base cut.
    public var extractedTriangles: Int
    /// Holes the repair closed: 0 for a surface that came out closed.
    public var filledHoles: Int
    /// What decoded the grid: the GPU's name with "16-bit" or "32-bit" (with "(values too large
    /// for 16-bit)" when a 16-bit GPU fell back), "CPU", or "grid" when one was handed over.
    public var decoder: String
    /// Grid points per side.
    public var resolution: Int
    /// Time decoding (0 for a grid), extracting the surface, and making it printable.
    public var decodeDuration: Duration
    /// Time extracting the surface.
    public var extractDuration: Duration
    /// Time repairing, scaling and cutting the base.
    public var printableDuration: Duration
}

/// Why no mesh was made.
public enum PhotoMeshError: Error, Hashable, Sendable {
    /// An input isn't readable or doesn't fit the others: a manifest, a sidecar, a shape, a radius.
    case badInput(String)
    /// An option isn't usable: a resolution under 2, a height that isn't positive, no iso level.
    case badOption(String)
    /// The field never crosses its iso level, so there's no surface.
    case noSurface
    /// The GPU was asked for and couldn't be used, or failed, or 16-bit was asked for and the
    /// weights don't fit it.
    case gpu(String)
    /// The decode would take `needed` bytes at its peak, over the `budget` given; nothing was
    /// allocated.
    case overMemoryBudget(needed: Int, budget: Int)
    /// The core panicked: a bug in the core, never in the input.
    case panicked(String)
}

/// Photo to 3D's shared half: a model's triplane (with its decoder) or a ready density or
/// signed-distance grid, made into a closed, printable mesh, the same on every platform.
///
/// The work is heavy (a 256³ grid is 16.8 million decoder queries), so each call runs off the
/// caller's actor and can take seconds.
public enum PhotoMeshing {
    /// `triplane` decoded with `decoder` (a `sampo3d-triplane-decoder` manifest, its sidecar beside
    /// it), meshed closed and made printable.
    public static func mesh(triplane: PhotoTriplane, decoder: URL,
                            options: PhotoMeshOptions) async throws -> (mesh: ViewportMesh, report: PhotoMeshReport) {
        let (decoderJSON, decoderSidecar) = try read(manifest: decoder)
        let input: FieldTriplane
        switch triplane {
        case .file(let url):
            let (json, sidecar) = try read(manifest: url)
            input = .manifest(json: json, sidecar: sidecar)
        case let .values(values, channels, rows, columns, radius):
            input = .values(channels: try count(channels), rows: try count(rows), columns: try count(columns),
                            values: values, radius: radius)
        }
        let ffiOptions = try options.ffi()
        let result = try await detached {
            try fieldMeshFromTriplane(triplane: input, decoderJson: decoderJSON, decoderSidecar: decoderSidecar,
                                      options: ffiOptions)
        }
        return output(result)
    }

    /// A ready grid (a `sampo3d-field-grid` manifest, its sidecar beside it), meshed closed and
    /// made printable. `options.resolution` and `options.decoder` don't apply.
    public static func mesh(grid: URL,
                            options: PhotoMeshOptions) async throws -> (mesh: ViewportMesh, report: PhotoMeshReport) {
        let (json, sidecar) = try read(manifest: grid)
        let ffiOptions = try options.ffi()
        let result = try await detached {
            try fieldMeshFromGrid(gridJson: json, gridSidecar: sidecar, options: ffiOptions)
        }
        return output(result)
    }

    /// A manifest's text and the bytes of the sidecar its `data.file` names, read by the core,
    /// which refuses a name that leads outside the manifest's folder.
    static func read(manifest: URL) throws -> (String, Data) {
        let file = try mapped { try fieldReadManifest(path: manifest.path(percentEncoded: false)) }
        return (file.json, file.sidecar)
    }

    static func count(_ n: Int) throws -> UInt32 {
        guard let value = UInt32(exactly: n), value > 0 else {
            throw PhotoMeshError.badInput("a triplane size of \(n)")
        }
        return value
    }

    /// Runs a core call off the caller's actor, its errors as ``PhotoMeshError``.
    static func detached<T: Sendable>(_ body: @escaping @Sendable () throws -> T) async throws -> T {
        try await Task.detached(priority: .userInitiated) {
            try mapped(body)
        }.value
    }

    /// Runs a core call, its errors as ``PhotoMeshError``.
    static func mapped<T>(_ body: () throws -> T) throws -> T {
        do {
            return try body()
        } catch let error as FieldMeshError {
            switch error {
            case .BadInput(let reason): throw PhotoMeshError.badInput(reason)
            case .BadOption(let reason): throw PhotoMeshError.badOption(reason)
            case .NoSurface: throw PhotoMeshError.noSurface
            case .Gpu(let reason): throw PhotoMeshError.gpu(reason)
            case let .OverMemoryBudget(needed, budget):
                throw PhotoMeshError.overMemoryBudget(needed: Int(clamping: needed), budget: Int(clamping: budget))
            case .Panicked(let reason): throw PhotoMeshError.panicked(reason)
            }
        }
    }

    static func output(_ result: FieldMeshResult) -> (mesh: ViewportMesh, report: PhotoMeshReport) {
        let flat = result.positions
        let positions = stride(from: 0, to: flat.count - 2, by: 3).map { SIMD3(flat[$0], flat[$0 + 1], flat[$0 + 2]) }
        let mesh = ViewportMesh(parts: [ViewportMesh.Part(positions: positions, indices: result.indices)],
                                sourceUnit: .millimeters, format: .threeMF)
        let b = result.bounds
        let report = PhotoMeshReport(
            isClosed: result.closed, triangleCount: Int(clamping: result.triangleCount),
            boundsMin: SIMD3(b[0], b[1], b[2]), boundsMax: SIMD3(b[3], b[4], b[5]),
            extractedTriangles: Int(clamping: result.extractedTriangles), filledHoles: Int(clamping: result.filledHoles),
            decoder: result.decoder, resolution: Int(result.resolution),
            decodeDuration: .milliseconds(result.decodeMs), extractDuration: .milliseconds(result.extractMs),
            printableDuration: .milliseconds(result.printableMs))
        return (mesh, report)
    }
}

extension PhotoMeshOptions {
    func ffi() throws -> FieldMeshOptions {
        let resolution: UInt32?
        if let r = self.resolution {
            guard let value = UInt32(exactly: r) else { throw PhotoMeshError.badOption("resolution \(r)") }
            resolution = value
        } else {
            resolution = nil
        }
        let choice: FieldDecoderChoice = switch decoder {
        case .automatic: .automatic
        case .gpu: .gpu
        case .gpuHalf: .gpuHalf
        case .cpu: .cpu
        }
        let budget: UInt64?
        if let b = memoryBudget {
            guard let value = UInt64(exactly: b) else { throw PhotoMeshError.badOption("memory budget \(b)") }
            budget = value
        } else {
            budget = nil
        }
        return FieldMeshOptions(resolution: resolution, isoLevel: isoLevel, heightMm: heightMM,
                                flatBase: flatBase, decoder: choice, memoryBudget: budget)
    }
}
