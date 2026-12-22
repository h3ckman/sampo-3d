// SPDX-License-Identifier: MPL-2.0
import SwiftUI
import Sampo3D
import Sampo3DFormats
import Sampo3DRealityKit

/// The bundled and imported models in a sidebar, the selected one in the detail column. On
/// iPhone the split view collapses into a stack.
struct ContentView: View {
    @State private var files = ModelFile.bundled
    @State private var selection: ModelFile?
    @State private var importing = false
    @State private var failure: String?
    @State private var benchmarking = ProcessInfo.processInfo.arguments.contains("-benchmark")
    @State private var measuringLoads = false

    var body: some View {
        NavigationSplitView {
            List(files, selection: $selection) { file in
                NavigationLink(value: file) {
                    Label(file.name, systemImage: "cube")
                }
            }
            .navigationTitle("Models")
            .toolbar {
                Button("Open", systemImage: "folder") { importing = true }
                Button("Benchmark", systemImage: "timer") { measuringLoads = true }
                Button("Renderer Benchmark", systemImage: "stopwatch") { benchmarking = true }
            }
            .sheet(isPresented: $measuringLoads) {
                NavigationStack {
                    BenchmarkScreen()
                        .toolbar {
                            ToolbarItem(placement: .cancellationAction) {
                                Button("Done") { measuringLoads = false }
                            }
                        }
                }
            }
            .fileImporter(isPresented: $importing, allowedContentTypes: ModelFile.contentTypes) { result in
                do {
                    let file = try ModelFile.importing(result.get())
                    files.append(file)
                    selection = file
                } catch {
                    failure = error.localizedDescription
                }
            }
            .fullScreenCover(isPresented: $benchmarking) {
                NavigationStack {
                    RendererBenchmark()
                        .toolbar { Button("Done") { benchmarking = false } }
                }
            }
            .alert("Can't Open the File", isPresented: .constant(failure != nil)) {
                Button("OK") { failure = nil }
            } message: {
                Text(failure ?? "")
            }
        } detail: {
            if let selection {
                PlateScreen(file: selection)
                    .id(selection)
            } else {
                ContentUnavailableView("Choose a Model", systemImage: "cube.transparent",
                                       description: Text("Pick a sample, or open an STL, OBJ, PLY, 3MF, glTF, or USDZ file."))
            }
        }
    }
}
