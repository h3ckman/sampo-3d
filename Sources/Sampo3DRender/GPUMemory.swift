// SPDX-License-Identifier: MPL-2.0
#if canImport(Sampo3DRenderFFI)
import Sampo3DRenderFFI

/// The most memory the app's process may use, in bytes, as the host measured it at launch.
///
/// The renderer caps its GPU memory budget at the smaller of this and Metal's
/// `recommendedMaxWorkingSetSize`: on an iPhone, Metal's figure is above what iOS lets the app
/// use (<doc:GPUMemoryBudget>). Sampo3D never asks the OS; on iOS, measure it once, early in
/// launch, as `os_proc_available_memory()` plus the process's `phys_footprint`, and pass it to
/// ``RenderContext/configureShared(processMemoryLimit:)``.
public struct ProcessMemoryLimit: Hashable, Sendable {
    /// The limit in bytes; never zero.
    public let bytes: UInt64

    /// A limit of `bytes`; nil for zero, which no process runs within.
    public init?(bytes: UInt64) {
        guard bytes > 0 else { return nil }
        self.bytes = bytes
    }
}

/// The GPU memory budget the renderer's device was opened with, on Metal.
public struct GPUMemoryBudget: Hashable, Sendable {
    /// Metal's `recommendedMaxWorkingSetSize` for the device, in bytes.
    public var workingSetBytes: UInt64
    /// The cap, in bytes: the smaller of the working set and the host's process limit.
    public var capBytes: UInt64
    /// The whole percent of the working set past which a creation fails with
    /// `VKR_ERR_OUT_OF_MEMORY`: 90 % of the cap, rounded down, and at least 1 (so past 90 % of
    /// a cap under 1/90 of the working set).
    public var resourceCreationPercent: UInt8
    /// The whole percent of the working set past which the device is lost: 96 % of the cap,
    /// rounded down, and at least one more than ``resourceCreationPercent`` (so it can pass 96 % of a
    /// cap under about 1/6 of the working set).
    public var deviceLossPercent: UInt8
}

/// What the renderer's device holds in GPU memory, in bytes, from wgpu's counters.
public struct GPUMemory: Hashable, Sendable {
    /// Bytes held by buffers.
    public var bufferBytes: UInt64
    /// Bytes held by textures.
    public var textureBytes: UInt64
}

/// How much GPU memory the renderer's device can still take before creations fail: what its
/// buffers and textures hold, against the budget's creation limit.
public struct GPUMemoryHeadroom: Hashable, Sendable {
    /// Bytes held by buffers and textures.
    public let usedBytes: UInt64
    /// Where creations start failing with `VKR_ERR_OUT_OF_MEMORY`, in bytes: the working set
    /// times ``GPUMemoryBudget/resourceCreationPercent`` / 100.
    public let limitBytes: UInt64
    /// What's left below the limit, in bytes; 0 once used reaches it.
    public let remainingBytes: UInt64
    /// Whether used has reached the limit.
    public let isAtLimit: Bool

    /// The headroom of `usedBytes` against `limitBytes`.
    public init(usedBytes: UInt64, limitBytes: UInt64) {
        self.usedBytes = usedBytes
        self.limitBytes = limitBytes
        isAtLimit = usedBytes >= limitBytes
        remainingBytes = isAtLimit ? 0 : limitBytes - usedBytes
    }
}

extension RenderContext {
    /// The GPU memory budget this context's device was opened with. Throws a `RenderError`
    /// off Metal (`VKR_ERR_UNAVAILABLE`), or with a renderer library from before the budget
    /// (until the library is built with `scripts/build-ffi.sh`).
    public func memoryBudget() throws -> GPUMemoryBudget {
        #if SAMPO3D_RENDER_MEMORY_BUDGET
        var budget = VKRMemoryBudget()
        try RenderError.check(vkr_context_memory_budget(handle, &budget))
        return GPUMemoryBudget(workingSetBytes: budget.working_set_bytes, capBytes: budget.cap_bytes,
                               resourceCreationPercent: budget.resource_creation_percent,
                               deviceLossPercent: budget.device_loss_percent)
        #else
        throw RenderError.withoutMemoryBudget
        #endif
    }

    /// What this context's buffers and textures hold in GPU memory now, from wgpu's counters,
    /// which the library `scripts/build-ffi.sh` and the releases build has. Throws a
    /// `RenderError` (`VKR_ERR_UNAVAILABLE`), never a 0, where they can't be read: with a
    /// library built without them, and on the iOS Simulator, whose Metal reports no sizes.
    public func gpuMemory() throws -> GPUMemory {
        #if SAMPO3D_RENDER_MEMORY_BUDGET
        var memory = VKRGpuMemory()
        try RenderError.check(vkr_context_gpu_memory(handle, &memory))
        return GPUMemory(bufferBytes: memory.buffer_bytes, textureBytes: memory.texture_bytes)
        #else
        throw RenderError.withoutMemoryBudget
        #endif
    }

    /// What this context's device can still take before creations fail: ``gpuMemory()``
    /// against ``memoryBudget()``'s creation limit. Throws the `RenderError` either of those
    /// throws: off Metal, on the iOS Simulator, where there's no budget and nothing to count,
    /// and with a library built without wgpu's counters.
    public func gpuMemoryHeadroom() throws -> GPUMemoryHeadroom {
        let budget = try memoryBudget()
        let memory = try gpuMemory()
        return GPUMemoryHeadroom(
            usedBytes: memory.bufferBytes + memory.textureBytes,
            limitBytes: budget.workingSetBytes * UInt64(budget.resourceCreationPercent) / 100)
    }
}

extension RenderError {
    /// A renderer library from before the GPU memory budget (h3ckman/sampo-3d#78).
    static let withoutMemoryBudget = RenderError(
        code: VKR_ERR_UNAVAILABLE,
        message: "this renderer library has no GPU memory budget; build it with scripts/build-ffi.sh")
}
#endif
