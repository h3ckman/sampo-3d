// SPDX-License-Identifier: MPL-2.0
//! The GPU memory budget and what the device holds, through the C ABI:
//! `vkr_context_memory_budget` and `vkr_context_gpu_memory` (`crate::memory`).

use super::{guarded, invalid};
use crate::{Context, Error};

/// The GPU memory budget the renderer's device was opened with, on Metal.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkrMemoryBudget {
    /// Metal's `recommendedMaxWorkingSetSize` for the device, in bytes.
    pub working_set_bytes: u64,
    /// The cap, in bytes: the smaller of the working set and the host's process limit.
    pub cap_bytes: u64,
    /// The whole percent of the working set past which a creation fails with
    /// `VKR_ERR_OUT_OF_MEMORY`: 90 % of the cap, rounded down, and at least 1 (so past 90 % of
    /// a cap under 1/90 of the working set).
    pub resource_creation_percent: u8,
    /// The whole percent of the working set past which wgpu loses the device: 96 % of the cap,
    /// rounded down, and at least one more than `resource_creation_percent` (so it can pass 96 % of a
    /// cap under about 1/6 of the working set).
    pub device_loss_percent: u8,
}

/// What the renderer's device holds in GPU memory, in bytes, from wgpu's counters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkrGpuMemory {
    /// Bytes held by buffers.
    pub buffer_bytes: u64,
    /// Bytes held by textures.
    pub texture_bytes: u64,
}

/// Fills `out` with the budget the context's device was opened with. `VKR_ERR_UNAVAILABLE` on
/// a backend other than Metal, whose budget Sampo3D doesn't read, and where Metal reports no
/// working set (the iOS Simulator), where the device opens with wgpu's default thresholds.
///
/// # Safety
/// `context` came from `vkr_context_create`; `out` is a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_memory_budget(
    context: *const Context,
    out: *mut VkrMemoryBudget,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        let budget = context.memory_budget().ok_or_else(|| {
            Error::Unavailable(
                "no memory budget: the backend isn't Metal, or Metal reports no working set \
                 (the iOS Simulator)"
                    .into(),
            )
        })?;
        let percent = |p: Option<u8>| {
            p.ok_or_else(|| Error::Gpu("the memory budget has no threshold".into()))
        };
        *out = VkrMemoryBudget {
            working_set_bytes: budget.working_set,
            cap_bytes: budget.cap,
            resource_creation_percent: percent(budget.thresholds.for_resource_creation)?,
            device_loss_percent: percent(budget.thresholds.for_device_loss)?,
        };
        Ok(())
    })
}

/// Fills `out` with what the context's buffers and textures hold now, from wgpu's counters,
/// which the Apple library (`sampo3d-ffi`) builds in by default. `VKR_ERR_UNAVAILABLE` in a
/// library built without `sampo3d-render`'s `memory-counters` feature, and on the iOS
/// Simulator, whose Metal reports a size of 0 for every buffer and texture.
///
/// # Safety
/// `context` came from `vkr_context_create`; `out` is a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_gpu_memory(
    context: *const Context,
    out: *mut VkrGpuMemory,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        let memory = context.gpu_memory()?;
        *out = VkrGpuMemory {
            buffer_bytes: memory.buffers,
            texture_bytes: memory.textures,
        };
        Ok(())
    })
}
