// SPDX-License-Identifier: MPL-2.0
import Foundation
import Sampo3DFormats

/// What a generator draws while its values are being edited, from
/// ``Generators/preview(_:values:context:)``: checked once, as a build is, with the build's
/// findings, size and bed-fit warning.
///
/// Only an exact build is saved, printed or exported. A ``Content/separate(_:)`` preview's parts
/// are for the screen: nothing turns a ``GeneratorPreviewPart`` into a ``GeneratorPart``, so
/// build with ``Generators/build(_:values:context:)`` on Save, Print and export.
public struct GeneratorPreview: Hashable, Sendable {
    /// What the preview draws.
    public enum Content: Hashable, Sendable {
        /// Each output's pieces (a plate, each letter) as separate shells that may touch or
        /// overlap, without the booleans that join them: for the screen only.
        case separate([GeneratorPreviewPart])
        /// The exact build: this generator has no faster preview, so this is what Save builds.
        case exact(GeneratorResult)
    }

    /// The separate parts, or the exact build.
    public var content: Content
    /// Warnings to show beside the preview, such as `parts.larger_than_bed`; never errors.
    public var findings: [GeneratorFinding]
    /// The box around the preview's own meshes: the size to show, and the box
    /// `parts.larger_than_bed` is judged by. For a separate preview it matches the exact build's
    /// box because the generator guarantees that; the tests allow 0.001 mm.
    public var bounds: GeneratorStats.Bounds?
    /// The values filled from the context and the defaults, every setting present.
    public var values: GeneratorValues

    /// A preview.
    public init(content: Content, findings: [GeneratorFinding] = [], bounds: GeneratorStats.Bounds? = nil,
                values: GeneratorValues = [:]) {
        self.content = content
        self.findings = findings
        self.bounds = bounds
        self.values = values
    }

    /// Everything to draw as one mesh, a `ViewportMesh.Part` per output, named by its id.
    ///
    /// A separate preview's mesh is tagged `.threeMF` only because `ViewportMesh` needs a
    /// format: it's for the screen and is never written to a file.
    public var mesh: ViewportMesh {
        switch content {
        case .separate(let parts): ViewportMesh(parts: parts.flatMap(\.mesh.parts), format: .threeMF)
        case .exact(let result): result.mesh
        }
    }
}

/// One output as a separate preview draws it: its pieces as separate closed shells in one mesh,
/// not one solid. For the screen only; it's never saved.
public struct GeneratorPreviewPart: Hashable, Sendable, Identifiable {
    /// One of the manifest's `outputs`, the one this previews, such as `keychain`: its title and
    /// color are that output's.
    public var id: String
    /// The output's pieces in millimeters, Z up: one `ViewportMesh.Part` named `id`. Tagged
    /// `.threeMF` only because `ViewportMesh` needs a format: it's for the screen and is never
    /// written to a file.
    public var mesh: ViewportMesh
    /// The box around them; `nil` when there are no positions.
    public var bounds: GeneratorStats.Bounds?

    /// A preview part.
    public init(id: String, mesh: ViewportMesh, bounds: GeneratorStats.Bounds?) {
        self.id = id
        self.mesh = mesh
        self.bounds = bounds
    }
}
