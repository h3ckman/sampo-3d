// SPDX-License-Identifier: MPL-2.0
import QuartzCore
import simd
import SwiftUI
import UIKit
import Sampo3D
import Sampo3DFormats
import Sampo3DRealityKit
import Sampo3DWGPU

/// Draws the same plate with RealityKit and with the wgpu renderer and times them: the first
/// frame after adding a mesh, frame intervals while orbiting (driven through the viewport's
/// orbit command, the path a finger drag takes), picking, and the app's memory footprint.
struct RendererBenchmark: View {
    enum Renderer: String, CaseIterable, Identifiable {
        case realityKit = "RealityKit", wgpu = "wgpu"
        var id: Self { self }
    }

    enum Size: String, CaseIterable, Identifiable {
        case small = "20 k", million = "1 M", fiveMillion = "5 M"
        var id: Self { self }
        /// Segments along and around a torus knot: triangles = 2 × along × around.
        var grid: (along: Int, around: Int) {
            switch self {
            case .small: (400, 25)
            case .million: (4_000, 125)
            case .fiveMillion: (10_000, 250)
            }
        }
    }

    @State private var renderer = Renderer.wgpu
    @State private var size = Size.small
    @State private var run: Run?
    @State private var results: [String] = []
    @State private var status = "Ready"

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Picker("Renderer", selection: $renderer) { ForEach(Renderer.allCases) { Text($0.rawValue).tag($0) } }
                    .pickerStyle(.segmented)
                Picker("Triangles", selection: $size) { ForEach(Size.allCases) { Text($0.rawValue).tag($0) } }
                    .pickerStyle(.segmented)
                Button("Run", systemImage: "stopwatch") { start() }
                    .disabled(run?.isFinished == false)
                Text(status).font(.caption.monospaced())
                ForEach(results.indices.reversed(), id: \.self) { i in
                    Text(results[i]).font(.caption2.monospaced()).accessibilityIdentifier("result-\(i)")
                }
            }
            .frame(maxHeight: 340)
            if let run {
                RunView(run: run).id(ObjectIdentifier(run))
            } else {
                Spacer()
            }
        }
        .navigationTitle("Renderer Benchmark")
    }

    private func start() {
        let size = self.size, renderer = self.renderer
        status = "Making a \(size.rawValue)-triangle mesh…"
        run = nil
        Task {
            let mesh = await Task.detached(priority: .userInitiated) { TorusKnot.mesh(along: size.grid.along, around: size.grid.around) }.value
            status = "Running \(renderer.rawValue), \(size.rawValue)…"
            let run = Run(renderer: renderer, size: size, mesh: mesh) { line in
                results.append(line)
                status = "Done"
                print("BENCHMARK \(line)")
            }
            self.run = run
        }
    }
}

/// One measurement: the scene, the clock, and the numbers as they come in.
@MainActor
@Observable
final class Run {
    let renderer: RendererBenchmark.Renderer
    let size: RendererBenchmark.Size
    let scene = ModelScene(stage: ViewportBounds(min: .zero, max: SIMD3(235, 235, 250)))
    #if canImport(Sampo3DRenderFFI)
    @ObservationIgnored private(set) var wgpu: WGPUPlateRenderer?
    #endif
    @ObservationIgnored private let mesh: ViewportMesh
    @ObservationIgnored private let report: (String) -> Void
    @ObservationIgnored var proxy: ViewportProxy?
    @ObservationIgnored private var link: CADisplayLink?
    @ObservationIgnored private var started = 0.0
    @ObservationIgnored private var appeared = false
    @ObservationIgnored private var firstFrame: Double?
    @ObservationIgnored private var gpuFirstFrame: Double?
    @ObservationIgnored private var memoryBefore = 0.0
    @ObservationIgnored private var ticks: [Double] = []
    @ObservationIgnored private var drawTimes: [Double] = []
    @ObservationIgnored private var phase = Phase.waitingForFirstFrame
    private(set) var isFinished = false

    private enum Phase { case waitingForFirstFrame, settling(until: Double), orbiting, done }
    private static let orbitFrames = 240

    init(renderer: RendererBenchmark.Renderer, size: RendererBenchmark.Size, mesh: ViewportMesh, report: @escaping (String) -> Void) {
        self.renderer = renderer
        self.size = size
        self.mesh = mesh
        self.report = report
        memoryBefore = Memory.footprintMB()
        started = CACurrentMediaTime()
        #if canImport(Sampo3DRenderFFI)
        if renderer == .wgpu {
            let wgpu = WGPUPlateRenderer(scene: scene)
            wgpu.onFirstFrame = { [weak self] in
                guard let self, gpuFirstFrame == nil else { return }
                gpuFirstFrame = CACurrentMediaTime() - started
            }
            wgpu.onFrame = { [weak self] seconds in
                guard let self, case .orbiting = phase else { return }
                drawTimes.append(seconds)
            }
            self.wgpu = wgpu
        }
        #endif
        scene.add(mesh, name: "Torus knot")
        let proxy = LinkProxy(self)
        let link = CADisplayLink(target: proxy, selector: #selector(LinkProxy.tick(_:)))
        // The display's full rate (120 Hz on ProMotion), so orbit numbers are measured there.
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    func didAppear(_ proxy: ViewportProxy) {
        self.proxy = proxy
        appeared = true
    }

    fileprivate func tick(_ link: CADisplayLink) {
        let now = CACurrentMediaTime()
        switch phase {
        case .waitingForFirstFrame:
            // The first display frame once the view is up: the main thread was free to draw.
            guard appeared else { return }
            firstFrame = now - started
            phase = .settling(until: now + 0.75)
        case .settling(let until):
            if now >= until {
                phase = .orbiting
                ticks = [link.timestamp]
            }
        case .orbiting:
            ticks.append(link.timestamp)
            proxy?.orbit(yaw: 2 * .pi / Float(Self.orbitFrames), pitch: 0)
            if ticks.count > Self.orbitFrames { finish() }
        case .done:
            break
        }
    }

    private func finish() {
        phase = .done
        link?.invalidate()
        let intervals = zip(ticks.dropFirst(), ticks).map { ($0 - $1) * 1000 }.sorted()
        let median = intervals[intervals.count / 2], p95 = intervals[Int(Double(intervals.count) * 0.95)]
        // A frame is slow when it took more than one and a half refresh intervals.
        let refresh = Double(UIScreen.main.maximumFramesPerSecond)
        let slow = intervals.filter { $0 > 1500 / refresh }.count
        let fps = Double(intervals.count) / ((ticks.last! - ticks.first!))
        // Picking the middle of the view, as a tap does.
        var pickTimes: [Double] = []
        var hit = false
        if let proxy {
            // On the object's middle, as a tap on it does.
            let middle = scene.objects.first.flatMap { proxy.project($0.bounds.center) }
                ?? CGPoint(x: proxy.size.width / 2, y: proxy.size.height / 2)
            for _ in 0..<5 {
                let start = CACurrentMediaTime()
                hit = scene.object(at: middle, camera: proxy.camera, in: proxy.size) != nil
                pickTimes.append((CACurrentMediaTime() - start) * 1000)
            }
        }
        pickTimes.sort()
        var line = String(format: "%@ %@: first %.0f ms", renderer.rawValue, size.rawValue, (firstFrame ?? 0) * 1000)
        if let gpuFirstFrame { line += String(format: " (GPU done %.0f)", gpuFirstFrame * 1000) }
        line += String(format: " · orbit %.0f fps on a %.0f Hz screen, %.1f/%.1f ms, %d slow · pick %.1f ms%@ · mem +%.0f MB",
                       fps, refresh, median, p95, slow, pickTimes[pickTimes.count / 2], hit ? "" : " (miss)", Memory.footprintMB() - memoryBefore)
        if !drawTimes.isEmpty {
            let draws = drawTimes.sorted()
            line += String(format: " · draw call %.2f ms", draws[draws.count / 2] * 1000)
        }
        isFinished = true
        report(line)
    }
}

@MainActor
private final class LinkProxy: NSObject {
    weak var run: Run?
    init(_ run: Run) { self.run = run }
    @objc func tick(_ link: CADisplayLink) {
        guard let run else { return link.invalidate() }
        run.tick(link)
    }
}

private struct RunView: View {
    let run: Run
    @State private var camera: ViewportCamera?

    var body: some View {
        Group {
            switch run.renderer {
            case .realityKit:
                ModelSceneView(scene: run.scene, camera: $camera) { proxy in
                    Color.clear.onAppear { run.didAppear(proxy) }
                }
            case .wgpu:
                #if canImport(Sampo3DRenderFFI)
                if let wgpu = run.wgpu {
                    WGPUModelSceneView(renderer: wgpu, camera: $camera) { proxy in
                        Color.clear.onAppear { run.didAppear(proxy) }
                    }
                }
                #else
                Text("Build the Rust library with scripts/build-ffi.sh")
                #endif
            }
        }
    }
}

/// The app's memory footprint, as the system counts it against its limit.
enum Memory {
    static func footprintMB() -> Double {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return result == KERN_SUCCESS ? Double(info.phys_footprint) / 1_048_576 : 0
    }
}

/// A (3, 7) torus knot tube about 120 mm across, with smooth normals: a closed, curved
/// mesh of any size.
enum TorusKnot {
    static func mesh(along: Int, around: Int) -> ViewportMesh {
        let (p, q): (Float, Float) = (3, 7)
        let radius: Float = 40, tube: Float = 9
        func curve(_ t: Float) -> SIMD3<Float> {
            let r = radius * (0.6 + 0.3 * cos(q * t))
            return SIMD3(r * cos(p * t), r * sin(p * t), radius * 0.35 * sin(q * t) + radius * 0.6)
        }
        var positions = [SIMD3<Float>](), normals = [SIMD3<Float>]()
        positions.reserveCapacity(along * around)
        normals.reserveCapacity(along * around)
        for i in 0..<along {
            let t = Float(i) / Float(along) * 2 * .pi
            let c = curve(t), next = curve(t + 0.001)
            let tangent = simd_normalize(next - c)
            let side = simd_normalize(simd_cross(tangent, SIMD3(0, 0, 1)))
            let up = simd_cross(side, tangent)
            for j in 0..<around {
                let a = Float(j) / Float(around) * 2 * .pi
                let n = side * cos(a) + up * sin(a)
                positions.append(c + n * tube)
                normals.append(n)
            }
        }
        var indices = [UInt32]()
        indices.reserveCapacity(along * around * 6)
        for i in 0..<along {
            for j in 0..<around {
                let a = UInt32(i * around + j), b = UInt32(((i + 1) % along) * around + j)
                let c = UInt32(((i + 1) % along) * around + (j + 1) % around), d = UInt32(i * around + (j + 1) % around)
                indices += [a, b, c, a, c, d]
            }
        }
        return ViewportMesh(parts: [.init(positions: positions, normals: normals, indices: indices)], format: .stl)
    }
}
