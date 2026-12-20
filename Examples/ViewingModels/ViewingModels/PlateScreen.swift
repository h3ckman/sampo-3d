// SPDX-License-Identifier: MPL-2.0
import SwiftUI
import Sampo3D
import Sampo3DFormats
import Sampo3DRealityKit
import Sampo3DWGPU

/// One model on a 235 mm plate: navigate, tap to select, drag to arrange, switch tools, undo,
/// and share a USDZ or a picture.
///
/// Reading runs off the main actor, and the USDZ and the picture are made only when someone
/// shares (``ModelExport``), so the main actor never waits on work that grows with the model.
///
/// The plate draws with the wgpu renderer when it's linked (forge D-56), or with RealityKit;
/// the Renderer menu switches between them to compare.
struct PlateScreen: View {
    let file: ModelFile
    @State private var scene = ModelScene(stage: ViewportBounds(min: .zero, max: SIMD3(235, 235, 250)))
    @State private var camera: ViewportCamera?
    @State private var state = LoadState.loading
    @AppStorage("PlateRenderer") private var renderer = PlateRenderer.preferred
    #if canImport(Sampo3DRenderFFI)
    @State private var wgpu: WGPUPlateRenderer?
    #endif

    enum PlateRenderer: String, CaseIterable, Identifiable {
        case wgpu = "wgpu", realityKit = "RealityKit"
        var id: Self { self }
        static var available: [PlateRenderer] {
            #if canImport(Sampo3DRenderFFI)
            allCases
            #else
            [.realityKit]
            #endif
        }
        static var preferred: PlateRenderer { available[0] }
    }

    enum LoadState { case loading, ready, failed(String) }

    var body: some View {
        Group {
            switch state {
            case .loading:
                ProgressView("Reading \(file.name)…")
            case .failed(let reason):
                ContentUnavailableView("Can't Open \(file.name)", systemImage: "exclamationmark.triangle",
                                       description: Text(reason))
            case .ready:
                plate.ignoresSafeArea(edges: .bottom)
            }
        }
        .navigationTitle(file.name)
        .toolbar { toolbar }
        .task { await load() }
    }

    @ViewBuilder
    private var plate: some View {
        #if canImport(Sampo3DRenderFFI)
        if renderer == .wgpu, let wgpu {
            WGPUModelSceneView(renderer: wgpu, camera: $camera)
        } else {
            ModelSceneView(scene: scene, camera: $camera)
        }
        #else
        ModelSceneView(scene: scene, camera: $camera)
        #endif
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem {
            Picker("Tool", selection: $scene.tool) {
                Label("Move", systemImage: "arrow.up.and.down.and.arrow.left.and.right").tag(ModelTool.move)
                Label("Rotate", systemImage: "rotate.right").tag(ModelTool.rotate)
                Label("Scale", systemImage: "arrow.up.left.and.arrow.down.right").tag(ModelTool.scale)
            }
            .pickerStyle(.segmented)
        }
        ToolbarItemGroup {
            Button("Undo", systemImage: "arrow.uturn.backward") { scene.undo() }
                .disabled(!scene.canUndo)
            Button("Redo", systemImage: "arrow.uturn.forward") { scene.redo() }
                .disabled(!scene.canRedo)
            Menu("Renderer", systemImage: "cube.transparent") {
                Picker("Renderer", selection: $renderer) {
                    ForEach(PlateRenderer.available) { Text($0.rawValue).tag($0) }
                }
            }
            ShareLink(item: scene.export(named: file.name), preview: SharePreview(file.name))
                .disabled(!isReady)
                .accessibilityIdentifier("Share")
        }
    }

    private func load() async {
        guard case .loading = state else { return }
        do {
            let url = file.url
            let mesh = try await Task.detached(priority: .userInitiated) { try ViewportMesh(contentsOf: url) }.value
            await scene.add(mesh, name: file.name)
            #if canImport(Sampo3DRenderFFI)
            wgpu = WGPUPlateRenderer(scene: scene)
            #endif
            state = .ready
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    private var isReady: Bool {
        if case .ready = state { true } else { false }
    }
}
