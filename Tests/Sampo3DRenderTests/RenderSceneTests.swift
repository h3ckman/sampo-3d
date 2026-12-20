// SPDX-License-Identifier: MPL-2.0
import CoreGraphics
import Testing
import Sampo3DRender
import simd

@MainActor
struct RenderSceneTests {
    @Test func lookAtPutsTheTargetStraightAhead() {
        let view = RenderFrame.lookAt(eye: [0, -100, 50], target: [0, 0, 0], up: [0, 0, 1])
        let p = view * SIMD4<Float>(0, 0, 0, 1)
        #expect(abs(p.x) < 1e-4 && abs(p.y) < 1e-4)
        #expect(abs(p.z + simd_length(SIMD3<Float>(0, -100, 50))) < 1e-3)
    }

    @Test func perspectiveMapsNearAndFarToZeroAndOne() {
        let m = RenderFrame.perspective(verticalFOV: .pi / 4, aspect: 1.5, near: 1, far: 1000)
        let near = m * SIMD4<Float>(0, 0, -1, 1), far = m * SIMD4<Float>(0, 0, -1000, 1)
        #expect(abs(near.z / near.w) < 1e-5)
        #expect(abs(far.z / far.w - 1) < 1e-4)
    }

    @Test func bedStyleDefaultsComeFromTheRenderer() {
        let style = RenderBedStyle()
        #expect(style.majorEvery == 5)
        #expect(style.plate.w == 1)
    }

    /// Every Apple platform this target builds for has Metal, the iOS Simulator included, so the
    /// shared context must open. wgpu 31 aborted the process here on the Simulator (#48).
    @Test func theSharedContextOpens() throws {
        let context = try #require(RenderContext.shared, "no wgpu context on this device")
        #expect(context.adapterDescription.contains("Metal"), "\(context.adapterDescription)")
    }

    /// Draws a cube on a bed with a highlight and handles offscreen; needs a GPU.
    @Test func drawsAPlateOffscreen() throws {
        guard let context = RenderContext.shared, let scene = RenderScene(context: context) else { return }
        try scene.setBed(size: [200, 200, 200], gridStep: 10)
        let corners: [SIMD3<Float>] = [[0, 0, 0], [30, 0, 0], [0, 30, 0], [30, 30, 0], [0, 0, 30], [30, 0, 30], [0, 30, 30], [30, 30, 30]]
        let indices: [UInt32] = [0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5]
        let id = try scene.addMesh(positions: corners, indices: indices)
        var at = matrix_identity_float4x4
        at.columns.3 = [85, 85, 0, 1]
        scene.setMesh(id, transform: at, color: [0.6, 0.65, 0.7, 1])
        #expect(!scene.isOutsideVolume(id))
        try scene.setHighlights([RenderHighlight(corners: [[80, 80, 0.2], [120, 80, 0.2], [120, 120, 0.2]], color: [0, 1, 0, 0.4])])
        scene.setHandles([RenderHandle(.torus, transform: at * simd_float4x4(diagonal: [30, 30, 30, 1]), color: [0, 0, 1, 1])])
        #expect(scene.gpuBytes > 0)

        let target = try RenderTarget(context: context, width: 128, height: 128)
        let frame = RenderFrame(view: RenderFrame.lookAt(eye: [100, -150, 200], target: [100, 100, 0], up: [0, 0, 1]),
                                projection: RenderFrame.perspective(verticalFOV: .pi / 4, aspect: 1, near: 1, far: 2000))
        try target.draw(scene, frame: frame)
        let image = try target.image()
        #expect(image.width == 128 && image.height == 128)
        let hit = scene.pick(in: target, frame: frame, x: 64, y: 64)
        #expect(hit?.mesh == id)
    }
}
