// SPDX-License-Identifier: MPL-2.0
//! The GPU memory budget the renderer opens its device with, and what its GPU allocations take.
//!
//! wgpu refuses a buffer, texture or query set whose creation would take the GPU's allocations
//! past 90 % of a cap ([`Error::OutOfMemory`] through [`Context::checked`]), and loses the device
//! past 96 % (forge's 3D memory plan, question 3). Those percents are wgpu's
//! `MemoryBudgetThresholds`, which apply to the backend's own budget: on Metal, the device's
//! `recommendedMaxWorkingSetSize`.
//!
//! On iOS that figure is above what the app may use: an iPhone 18 Pro reports 8.59 GB, and iOS
//! ends the app at 3.51 GB, or 6.40 GB with the increased-memory-limit entitlement
//! (`spec/memory/devices/`, h3ckman/sampo-3d#78). So the cap is the smaller of Metal's figure
//! and the app's process limit, which the host measures at launch and passes in
//! ([`ProcessMemoryLimit`]); Sampo3D never asks the OS. wgpu's check covers the GPU's
//! allocations only; the rest of the process's memory stays the host's to manage.
//!
//! [`Context::checked`]: crate::Context::checked

use std::num::NonZeroU64;

use crate::Error;

/// The share of the cap a creation may take the GPU's allocations to; past it, the creation
/// fails with [`Error::OutOfMemory`].
pub const RESOURCE_CREATION_PERCENT: u8 = 90;
/// The share of the cap past which wgpu loses the device.
pub const DEVICE_LOSS_PERCENT: u8 = 96;

/// The most memory the app's process may use, in bytes, as the host measured it at launch.
///
/// On iOS: `os_proc_available_memory()` plus the process's `phys_footprint` (from
/// `task_info(TASK_VM_INFO)`), read once, early in launch. Never zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProcessMemoryLimit(NonZeroU64);

impl ProcessMemoryLimit {
    /// A limit of `bytes`; `None` for zero, which no process runs within.
    pub const fn from_bytes(bytes: u64) -> Option<ProcessMemoryLimit> {
        match NonZeroU64::new(bytes) {
            Some(bytes) => Some(ProcessMemoryLimit(bytes)),
            None => None,
        }
    }

    /// The limit in bytes.
    pub const fn bytes(self) -> u64 {
        self.0.get()
    }
}

/// The budget the renderer's device was opened with, on Metal: [`Context::memory_budget`].
///
/// [`Context::memory_budget`]: crate::Context::memory_budget
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuMemoryBudget {
    /// Metal's `recommendedMaxWorkingSetSize` for the device, in bytes: the budget wgpu's
    /// percents apply to.
    pub working_set: u64,
    /// The cap, in bytes: the smaller of `working_set` and the host's process limit.
    pub cap: u64,
    /// wgpu's thresholds, as whole percents of `working_set`, that put 90 % and 96 % at `cap`,
    /// within the floors [`GpuMemoryBudget::new`] gives them.
    pub thresholds: wgpu::MemoryBudgetThresholds,
}

impl GpuMemoryBudget {
    /// The budget for a device whose Metal working set is `working_set` bytes, capped by
    /// `process_limit` if the host gave one.
    ///
    /// wgpu's thresholds are whole percents of the working set, so a smaller cap scales them:
    /// 90 × cap ÷ working set, rounded down, and never below 1 (0 would refuse every creation).
    /// Rounding down keeps them within 90 % and 96 % of the cap, except at that floor: for a
    /// cap under 1/90 of the working set, 1 % is past 90 % of the cap. Device loss is kept at
    /// least one percent above creation (scaling alone makes them equal for a cap under about
    /// 1/6 of the working set), so a creation is refused before the device is lost.
    ///
    /// A working set of 0 (the iOS Simulator's Metal) is refused: there's nothing to cap.
    pub fn new(
        working_set: u64,
        process_limit: Option<ProcessMemoryLimit>,
    ) -> Result<GpuMemoryBudget, Error> {
        if working_set == 0 {
            return Err(Error::Unavailable(
                "Metal reported a recommended working set of 0 bytes".into(),
            ));
        }
        let cap = process_limit.map_or(working_set, |limit| limit.bytes().min(working_set));
        let scale = |percent: u8| {
            let scaled = u128::from(percent) * u128::from(cap) / u128::from(working_set);
            // cap <= working_set, so scaled <= percent and fits a u8.
            (scaled as u8).max(1)
        };
        let creation = scale(RESOURCE_CREATION_PERCENT);
        // creation <= 90, so creation + 1 <= DEVICE_LOSS_PERCENT.
        let loss = scale(DEVICE_LOSS_PERCENT).max(creation + 1);
        Ok(GpuMemoryBudget {
            working_set,
            cap,
            thresholds: wgpu::MemoryBudgetThresholds {
                for_resource_creation: Some(creation),
                for_device_loss: Some(loss),
            },
        })
    }
}

/// The budget to open a Metal device with, if any: none when Metal reports a working set of 0
/// (the iOS Simulator) and the host passed no limit, so the device opens with wgpu's default
/// thresholds; a limit against a working set of 0 is refused.
#[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
pub(crate) fn metal_budget(
    working_set: u64,
    process_limit: Option<ProcessMemoryLimit>,
) -> Result<Option<GpuMemoryBudget>, Error> {
    if working_set == 0 && process_limit.is_none() {
        return Ok(None);
    }
    GpuMemoryBudget::new(working_set, process_limit).map(Some)
}

/// The thresholds on a backend whose budget Sampo3D doesn't read (Vulkan): 90 % and 96 % of
/// the backend's own budget.
#[cfg_attr(target_vendor = "apple", allow(dead_code))]
pub(crate) const BACKEND_THRESHOLDS: wgpu::MemoryBudgetThresholds = wgpu::MemoryBudgetThresholds {
    for_resource_creation: Some(RESOURCE_CREATION_PERCENT),
    for_device_loss: Some(DEVICE_LOSS_PERCENT),
};

/// What the renderer's device holds in GPU memory, in bytes, from wgpu's counters:
/// [`Context::gpu_memory`].
///
/// [`Context::gpu_memory`]: crate::Context::gpu_memory
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuMemory {
    /// Bytes held by buffers.
    pub buffers: u64,
    /// Bytes held by textures.
    pub textures: u64,
}

/// Metal's `recommendedMaxWorkingSetSize` for the device behind `adapter`, read the way wgpu's
/// Metal backend reads it.
#[cfg(target_vendor = "apple")]
pub(crate) fn metal_working_set(adapter: &wgpu::Adapter) -> Result<u64, Error> {
    use objc2_metal::MTLDevice as _;
    // SAFETY: the guard only reads a property of the adapter's device and destroys nothing.
    let hal = unsafe { adapter.as_hal::<wgpu::hal::api::Metal>() }
        .ok_or_else(|| Error::Unavailable("the adapter isn't a Metal adapter".into()))?;
    Ok(hal.raw_device().recommendedMaxWorkingSetSize())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Metal's figure on an iPhone 18 Pro (spec/memory/devices/); tests/memory_budget.rs runs
    // the committed profiles themselves.
    const IPHONE_WORKING_SET: u64 = 8_589_950_976;

    fn thresholds(budget: &GpuMemoryBudget) -> (u8, u8) {
        (
            budget.thresholds.for_resource_creation.unwrap(),
            budget.thresholds.for_device_loss.unwrap(),
        )
    }

    #[test]
    fn without_a_process_limit_the_cap_is_metals_figure() {
        let budget = GpuMemoryBudget::new(IPHONE_WORKING_SET, None).unwrap();
        assert_eq!(budget.cap, IPHONE_WORKING_SET);
        assert_eq!(thresholds(&budget), (90, 96));
    }

    #[test]
    fn a_process_limit_above_metals_figure_changes_nothing() {
        let limit = ProcessMemoryLimit::from_bytes(IPHONE_WORKING_SET * 2);
        let budget = GpuMemoryBudget::new(IPHONE_WORKING_SET, limit).unwrap();
        assert_eq!(budget.cap, IPHONE_WORKING_SET);
        assert_eq!(thresholds(&budget), (90, 96));
    }

    #[test]
    fn a_process_limit_below_metals_figure_scales_the_percents_down() {
        // Half the working set: 45 % and 48 % of it are 90 % and 96 % of the cap.
        let limit = ProcessMemoryLimit::from_bytes(IPHONE_WORKING_SET / 2);
        let budget = GpuMemoryBudget::new(IPHONE_WORKING_SET, limit).unwrap();
        assert_eq!(budget.cap, IPHONE_WORKING_SET / 2);
        assert_eq!(thresholds(&budget), (45, 48));
    }

    #[test]
    fn scaled_percents_round_down() {
        // A third: 30 % and 32 % exactly; a byte less rounds both down.
        let third = ProcessMemoryLimit::from_bytes(300);
        assert_eq!(
            thresholds(&GpuMemoryBudget::new(900, third).unwrap()),
            (30, 32)
        );
        let under = ProcessMemoryLimit::from_bytes(299);
        assert_eq!(
            thresholds(&GpuMemoryBudget::new(900, under).unwrap()),
            (29, 31)
        );
    }

    #[test]
    fn a_tiny_process_limit_never_scales_to_zero() {
        let limit = ProcessMemoryLimit::from_bytes(1);
        let budget = GpuMemoryBudget::new(IPHONE_WORKING_SET, limit).unwrap();
        assert_eq!(thresholds(&budget), (1, 2));
    }

    #[test]
    fn device_loss_stays_above_creation() {
        // A tenth of the working set scales to 9 % and 9 %: loss moves to 10 %.
        let tenth = ProcessMemoryLimit::from_bytes(100);
        assert_eq!(
            thresholds(&GpuMemoryBudget::new(1000, tenth).unwrap()),
            (9, 10)
        );
        for cap in 1..=1000 {
            let limit = ProcessMemoryLimit::from_bytes(cap);
            let (creation, loss) = thresholds(&GpuMemoryBudget::new(1000, limit).unwrap());
            assert!(
                creation >= 1 && loss > creation && loss <= DEVICE_LOSS_PERCENT,
                "{cap}"
            );
        }
    }

    #[test]
    fn the_simulators_zero_working_set_opens_without_a_budget() {
        // spec/memory/examples/device-profile-simulator.json: Metal reports 0 there.
        assert_eq!(metal_budget(0, None), Ok(None));
        let limit = ProcessMemoryLimit::from_bytes(1 << 30);
        assert!(matches!(metal_budget(0, limit), Err(Error::Unavailable(_))));
        assert_eq!(
            metal_budget(IPHONE_WORKING_SET, None),
            GpuMemoryBudget::new(IPHONE_WORKING_SET, None).map(Some)
        );
    }

    #[test]
    fn a_zero_working_set_is_refused() {
        assert!(matches!(
            GpuMemoryBudget::new(0, None),
            Err(Error::Unavailable(_))
        ));
    }

    #[test]
    fn a_zero_process_limit_cant_be_written() {
        assert_eq!(ProcessMemoryLimit::from_bytes(0), None);
    }
}
