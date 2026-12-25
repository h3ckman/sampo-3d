# The GPU memory budget

How much GPU memory the renderer lets itself use, and what the host passes in.

## Overview

The renderer opens its device with a GPU memory budget. A buffer or texture whose creation
would take the GPU's allocations past **90 %** of a cap fails with `VKR_ERR_OUT_OF_MEMORY`
(``RenderError``), and past **96 %** wgpu loses the device. Both are wgpu's
`MemoryBudgetThresholds`, which wgpu's Metal backend applies to the device's
`recommendedMaxWorkingSetSize`.

The budget covers the GPU's allocations only. The rest of the process (decoded files, meshes
on the CPU, the host's own work) is the host's to budget.

### What the cap is

- **On the Mac,** the cap is Metal's `recommendedMaxWorkingSetSize`.
- **On iOS,** it's the smaller of Metal's figure and the app's process limit at launch.
- **On the iOS Simulator,** Metal reports a working set of 0, so there's no cap: the device
  opens with wgpu's default thresholds, and ``RenderContext/memoryBudget()`` throws
  (`VKR_ERR_UNAVAILABLE`). A process limit there is refused.

On an iPhone, Metal's figure is well above what iOS lets the app use. The sample app's memory
probe measured an iPhone 18 Pro (iPhone19,2) on iOS 27.2.1 on 2026-12-23:

| | Entitlement off | Increased memory limit on |
|---|---|---|
| Metal's `recommendedMaxWorkingSetSize` | 8.59 GB | 8.59 GB |
| Process limit estimated at launch | 3.54 GB | 6.44 GB |
| Footprint when iOS ended the app | 3.51 GB | 6.40 GB |

The launch estimate (`os_proc_available_memory()` plus the process's `phys_footprint`) was
within 0.75 % of where iOS ended the app. With Metal's figure as the cap, the renderer would
start refusing allocations at 7.7 GB, long after iOS had ended the app. The profiles are in
the repository's
[`spec/memory/devices`](https://github.com/h3ckman/sampo-3d/tree/main/spec/memory/devices),
and the discussion in
[h3ckman/sampo-3d#78](https://github.com/h3ckman/sampo-3d/issues/78).

### How the percents are scaled

wgpu takes whole percents of Metal's figure, so a smaller cap scales them: 90 × cap ÷ Metal's
figure, rounded down, and never below 1. Device loss stays at least one percent above
creation, so a creation is refused before the device is lost. With the entitlement off above, that's 37 % and
39 % of 8.59 GB: 3.18 GB for creations and 3.35 GB for device loss, both below the 3.51 GB
where iOS ended the app; with it on, 67 % and 71 %, 5.76 GB and 6.10 GB, below 6.40 GB.
``RenderContext/memoryBudget()`` reports the cap and the percents the device was opened with.

### What the host passes

Sampo3D never asks the OS for the limit: the host measures it once, early in launch, and
passes it in before anything uses ``RenderContext/shared``.

```swift
#if os(iOS) && !targetEnvironment(simulator) && !targetEnvironment(macCatalyst)
import os

var info = task_vm_info_data_t()
var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
let status = withUnsafeMutablePointer(to: &info) {
    $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
        task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
    }
}
let available = UInt64(os_proc_available_memory())
// 0 means iOS gave no figure: pass no limit rather than a footprint-sized one.
if status == KERN_SUCCESS, available > 0,
   let limit = ProcessMemoryLimit(bytes: available + info.phys_footprint) {
    try RenderContext.configureShared(processMemoryLimit: limit)
}
#endif
```

On the Mac, the Simulator and Mac Catalyst, pass nothing: `os_proc_available_memory()` returns 0
there. Through the C ABI, `vkr_context_create` takes a pointer to the limit
in bytes, or NULL for none.

### What the device holds

``RenderContext/gpuMemory()`` reads what the device's buffers and textures hold now, from
wgpu's counters, which the released library and `scripts/build-ffi.sh` build in. A library
built without them throws rather than reporting 0. So does the iOS Simulator
(`VKR_ERR_UNAVAILABLE`), whose Metal reports a size of 0 for every buffer and texture.

``RenderContext/gpuMemoryHeadroom()`` puts that against the budget in one call: the bytes used,
the creation limit (the working set times ``GPUMemoryBudget/resourceCreationPercent`` / 100),
what's left below it, and whether it's reached. It throws whatever either reading throws, so
there's none on the iOS Simulator, where there's no budget and nothing to count.

```swift
let headroom = try RenderContext.shared?.gpuMemoryHeadroom()
if let headroom, headroom.remainingBytes < 256 << 20 {
    // Under 256 MB left before creations fail: drop caches, or decline the next load.
}
```

On the Mac, the counters cost nothing measurable: with them on and off, the medians of
creating and releasing 1,000 64 KB buffers, 100 textures of 512 × 512, and drawing a sphere
of 100,352 triangles at 1024 × 1024 differed by under 1 %, inside the runs' own spread of 3 %
to 25 % (an M3 Max, `Mac15,10`, on 2026-12-23; the run files are in the repository's
[`sampo3d-bench/runs`](https://github.com/h3ckman/sampo-3d/tree/main/rust/crates/sampo3d-bench/runs/2026-12-23-mac15-10-render)).
