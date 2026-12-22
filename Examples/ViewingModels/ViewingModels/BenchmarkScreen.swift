// SPDX-License-Identifier: MPL-2.0
import SwiftUI
import Sampo3D
import Sampo3DFormats
import Sampo3DRealityKit

/// Times how long models take to reach the screen, stage by stage: reading the file, placing it
/// on the plate, building RealityKit's meshes, and the first frame. It opens the bundled models
/// and any file in the app's Documents/Benchmark folder (put big ones there with Files or
/// Finder), one at a time, after a first scene that warms RealityKit up, and keeps the results
/// in Documents/Benchmark Results Debug.json or Release.json.
struct BenchmarkScreen: View {
    @State private var results: [Result] = []
    @State private var scene: ModelScene?
    @State private var camera: ViewportCamera?
    @State private var running: String?

    struct Result: Identifiable, Codable {
        var id: String { file }
        var file: String
        var triangles: Int
        var megabytes: Double
        var read: Double
        var add: Double
        var meshes: Double
        var firstFrame: Double
        /// The longest the main actor was busy while the model loaded: how long the screen froze.
        var longestStall: Double
        /// From the start of reading to the first frame.
        var total: Double { read + firstFrame }
    }

    var body: some View {
        VStack(spacing: 0) {
            Group {
                if let scene {
                    ModelSceneView(scene: scene, camera: $camera)
                } else {
                    Color.clear
                }
            }
            .frame(height: 220)
            List {
                Section {
                    ForEach(results) { result in
                        VStack(alignment: .leading, spacing: 2) {
                            Text("\(result.file): \(result.triangles.formatted()) triangles, \(result.megabytes, format: .number.precision(.fractionLength(1))) MB")
                                .font(.headline)
                            Text("read \(ms(result.read)) · add \(ms(result.add)) · meshes \(ms(result.meshes)) · first frame \(ms(result.firstFrame)) · total \(ms(result.total)) · longest stall \(ms(result.longestStall))")
                                .font(.caption.monospacedDigit())
                        }
                        .accessibilityElement(children: .combine)
                        .accessibilityIdentifier(result.file)
                        // Verbatim, so the number has no thousands separator and the UI test can read it.
                        .accessibilityValue(Text(verbatim: "\(Int((result.total * 1000).rounded())) ms"))
                    }
                } footer: {
                    Text("\(Self.configuration) build. Times in milliseconds; first frame counts from the start of adding.")
                }
            }
        }
        .navigationTitle(running.map { "Timing \($0)…" } ?? "Benchmark")
        .toolbar {
            Button("Run", systemImage: "stopwatch") { Task { await run() } }
                .disabled(running != nil)
        }
    }

    static var configuration: String {
        #if DEBUG
        "Debug"
        #else
        "Release"
        #endif
    }

    private func ms(_ seconds: Double) -> String { (seconds * 1000).formatted(.number.precision(.fractionLength(0))) }

    static var folder: URL {
        URL.documentsDirectory.appendingPathComponent("Benchmark", isDirectory: true)
    }

    private func run() async {
        try? FileManager.default.createDirectory(at: Self.folder, withIntermediateDirectories: true)
        let extra = (try? FileManager.default.contentsOfDirectory(at: Self.folder, includingPropertiesForKeys: nil)) ?? []
        let readable = Set(["stl", "obj", "ply", "3mf", "gltf", "glb", "usd", "usda", "usdc", "usdz"])
        let files = ModelFile.bundled.map(\.url)
            + extra.filter { readable.contains($0.pathExtension.lowercased()) }.sorted { $0.lastPathComponent < $1.lastPathComponent }
        results = []
        // RealityKit's first scene in a process costs far more than any small file: time it on
        // its own, with the first bundled model, so the rows below are the models' own.
        if let first = files.first {
            running = "RealityKit start-up"
            if var result = await time(first) {
                result.file = "RealityKit start-up (\(first.lastPathComponent), first scene)"
                results.append(result)
            }
            scene = nil
            try? await Task.sleep(for: .milliseconds(300))
        }
        for url in files {
            running = url.lastPathComponent
            if let result = await time(url) { results.append(result) }
            scene = nil
            try? await Task.sleep(for: .milliseconds(300))
        }
        running = nil
        let report = URL.documentsDirectory.appendingPathComponent("Benchmark Results \(Self.configuration).json")
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        try? encoder.encode(results).write(to: report)
    }

    private func time(_ url: URL) async -> Result? {
        // The timed window is opening the file into a scene that's already on screen (Alex,
        // 2026-12-19). Building a new RealityKit view holds the main actor for one to two
        // seconds, and a yield doesn't make SwiftUI finish it first, so that one-off build would
        // land inside the window on some runs and not on others. So the empty scene goes on
        // screen first, and the clock and the stall watch start once it has drawn a frame.
        let scene = ModelScene(stage: ViewportBounds(min: .zero, max: SIMD3(235, 235, 250)))
        camera = nil
        self.scene = scene
        guard await waitForFirstFrame(of: scene) else { return nil }

        let clock = ContinuousClock()
        let watch = StallWatch()
        defer { watch.stop() }
        let start = clock.now
        guard let mesh = try? await Task.detached(priority: .userInitiated, operation: { try ViewportMesh(contentsOf: url) }).value
        else { return nil }
        let read = clock.now - start
        await scene.add(mesh, name: url.lastPathComponent)
        let deadline = clock.now + .seconds(300)
        while scene.loadTimings?.firstFrame == nil, clock.now < deadline {
            try? await Task.sleep(for: .milliseconds(2))
        }
        guard let timings = scene.loadTimings, let firstFrame = timings.firstFrame else { return nil }
        let bytes = (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
        return Result(file: url.lastPathComponent,
                      triangles: mesh.parts.reduce(0) { $0 + $1.indices.count / 3 },
                      megabytes: Double(bytes) / 1_048_576,
                      read: read.seconds, add: timings.add.seconds,
                      meshes: timings.meshes?.seconds ?? 0, firstFrame: firstFrame.seconds,
                      longestStall: watch.longest.seconds)
    }

    /// Waits until the scene's view has drawn a frame, and returns false if it doesn't within a
    /// minute. A scene reports a frame only once an object it was given is drawn, from
    /// RealityKit's own frame update in the view, so this adds a one-triangle marker, waits for
    /// that frame, and takes the marker away again.
    private func waitForFirstFrame(of scene: ModelScene) async -> Bool {
        let marker = ViewportMesh(parts: [ViewportMesh.Part(positions: [.zero, SIMD3(1, 0, 0), SIMD3(0, 1, 0)],
                                                             indices: [0, 1, 2])],
                                  format: .stl)
        let id = await scene.add(marker, name: "Marker")
        defer { scene.remove(id) }
        let clock = ContinuousClock()
        let deadline = clock.now + .seconds(60)
        while scene.loadTimings?.firstFrame == nil, clock.now < deadline {
            try? await Task.sleep(for: .milliseconds(2))
        }
        return scene.loadTimings?.firstFrame != nil
    }
}

/// Measures the longest stretch the main actor is busy, by asking it every 5 ms.
@MainActor
final class StallWatch {
    private(set) var longest: Duration = .zero
    private var task: Task<Void, Never>?

    init() {
        task = Task { @MainActor [weak self] in
            let clock = ContinuousClock()
            while !Task.isCancelled {
                let asked = clock.now
                try? await Task.sleep(for: .milliseconds(5))
                let late = clock.now - asked - .milliseconds(5)
                if let self, late > self.longest { self.longest = late }
            }
        }
    }

    func stop() { task?.cancel() }
}

extension Duration {
    var seconds: Double { Double(components.seconds) + Double(components.attoseconds) / 1e18 }
}
