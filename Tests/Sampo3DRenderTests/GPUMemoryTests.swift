// SPDX-License-Identifier: MPL-2.0
import Testing
import Sampo3DRender
import Sampo3DRenderFFI

@Suite("GPU memory budget")
struct GPUMemoryTests {
    @Test func aZeroProcessLimitCantBeWritten() {
        #expect(ProcessMemoryLimit(bytes: 0) == nil)
        #expect(ProcessMemoryLimit(bytes: 1)?.bytes == 1)
    }

    #if SAMPO3D_RENDER_MEMORY_BUDGET
    /// Without a process limit (the tests configure none), the shared context's budget is
    /// Metal's own figure, with wgpu's thresholds at 90 % and 96 %. The iOS Simulator's Metal
    /// reports no working set, so there the context opens without a budget.
    @Test func theSharedContextOpensAtNinetyAndNinetySixPercentOfMetalsFigure() throws {
        guard let context = RenderContext.shared else { return }
        #if targetEnvironment(simulator)
        #expect(throws: RenderError.self) { try context.memoryBudget() }
        #else
        let budget = try context.memoryBudget()
        #expect(budget.workingSetBytes > 0)
        #expect(budget.capBytes == budget.workingSetBytes)
        #expect(budget.resourceCreationPercent == 90)
        #expect(budget.deviceLossPercent == 96)
        #endif
    }

    /// Once the shared context is made, a limit can't change it.
    @Test func aLimitAfterTheSharedContextIsMadeIsRefused() throws {
        guard RenderContext.shared != nil else { return }
        #expect(throws: RenderError.self) {
            try RenderContext.configureShared(processMemoryLimit: ProcessMemoryLimit(bytes: 1 << 30))
        }
    }

    /// The library `scripts/build-ffi.sh` builds has wgpu's counters, so a mesh's buffers show.
    @Test func theCountersFollowAMesh() throws {
        guard let context = RenderContext.shared else { return }
        let before = try context.gpuMemory()
        let positions = (0..<30_000).map { i in SIMD3<Float>(Float(i), 0, Float(i % 7)) }
        let mesh = try RenderMesh(context: context, positions: positions, indices: (0..<30_000).map(UInt32.init))
        let after = try context.gpuMemory()
        #expect(after.bufferBytes >= before.bufferBytes + UInt64(positions.count * 12))
        withExtendedLifetime(mesh) {}
    }

    /// Once a scene adds a mesh, the device holds buffer bytes, and the counters say so.
    @Test @MainActor func aScenesMeshShowsInTheCounters() throws {
        guard let context = RenderContext.shared, let scene = RenderScene(context: context) else { return }
        let corners: [SIMD3<Float>] = [[0, 0, 0], [30, 0, 0], [0, 30, 0], [30, 30, 0]]
        _ = try scene.addMesh(positions: corners, indices: [0, 2, 1, 1, 2, 3])
        let memory = try context.gpuMemory()
        #expect(memory.bufferBytes > 0)
    }
    #endif
}
