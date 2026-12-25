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

    @Test func headroomIsWhatsLeftBelowTheLimit() {
        let below = GPUMemoryHeadroom(usedBytes: 300, limitBytes: 1_000)
        #expect(below.remainingBytes == 700)
        #expect(!below.isAtLimit)
        let at = GPUMemoryHeadroom(usedBytes: 1_000, limitBytes: 1_000)
        #expect(at.remainingBytes == 0)
        #expect(at.isAtLimit)
        let past = GPUMemoryHeadroom(usedBytes: 1_200, limitBytes: 1_000)
        #expect(past.remainingBytes == 0)
        #expect(past.isAtLimit)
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
    /// Other suites share the context and free buffers in parallel, so this checks the mesh's
    /// own bytes, not a difference from an earlier reading. The iOS Simulator's Metal reports 0
    /// for every size the counters add up, so there the reading throws.
    @Test func theCountersFollowAMesh() throws {
        guard let context = RenderContext.shared else { return }
        let positions = (0..<30_000).map { i in SIMD3<Float>(Float(i), 0, Float(i % 7)) }
        let mesh = try RenderMesh(context: context, positions: positions, indices: (0..<30_000).map(UInt32.init))
        #if targetEnvironment(simulator)
        let error = #expect(throws: RenderError.self) { try context.gpuMemory() }
        #expect(error?.code == VKR_ERR_UNAVAILABLE)
        #expect(error?.message.contains("Simulator") == true)
        #else
        let after = try context.gpuMemory()
        #expect(after.bufferBytes >= UInt64(positions.count * 12))
        #endif
        withExtendedLifetime(mesh) {}
    }

    /// Once a scene adds a mesh, the device holds buffer bytes, and the counters say so; on the
    /// iOS Simulator the reading throws, never a 0.
    @Test @MainActor func aScenesMeshShowsInTheCounters() throws {
        guard let context = RenderContext.shared, let scene = RenderScene(context: context) else { return }
        let corners: [SIMD3<Float>] = [[0, 0, 0], [30, 0, 0], [0, 30, 0], [30, 30, 0]]
        _ = try scene.addMesh(positions: corners, indices: [0, 2, 1, 1, 2, 3])
        #if targetEnvironment(simulator)
        let error = #expect(throws: RenderError.self) { try context.gpuMemory() }
        #expect(error?.code == VKR_ERR_UNAVAILABLE)
        #else
        let memory = try context.gpuMemory()
        #expect(memory.bufferBytes > 0)
        #endif
    }

    /// Headroom is the counters against the budget's creation limit; with no budget (the iOS
    /// Simulator), it throws as the budget does.
    @Test func headroomComesFromTheCountersAndTheBudget() throws {
        guard let context = RenderContext.shared else { return }
        #if targetEnvironment(simulator)
        #expect(throws: RenderError.self) { try context.gpuMemoryHeadroom() }
        #else
        let budget = try context.memoryBudget()
        let headroom = try context.gpuMemoryHeadroom()
        #expect(headroom.limitBytes == budget.workingSetBytes * UInt64(budget.resourceCreationPercent) / 100)
        #expect(headroom.usedBytes > 0)
        #expect(headroom.remainingBytes == headroom.limitBytes - headroom.usedBytes)
        #expect(!headroom.isAtLimit)
        #endif
    }
    #endif
}
