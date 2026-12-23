// SPDX-License-Identifier: MPL-2.0
//! The GPU memory budget (`sampo3d_render::memory`): the cap arithmetic on the committed device
//! profiles, and, with a GPU, the thresholds the device opens with, a creation past them, and
//! the counters. Without a GPU the GPU tests pass with a note, or fail with VKR_REQUIRE_GPU=1.

use std::path::{Path, PathBuf};

use sampo3d_render::ffi::memory::{VkrMemoryBudget, vkr_context_memory_budget};
use sampo3d_render::ffi::{
    VKR_ERR_INVALID_ARGUMENT, VKR_OK, vkr_context_create, vkr_context_destroy,
};
use sampo3d_render::memory::{DEVICE_LOSS_PERCENT, RESOURCE_CREATION_PERCENT};
use sampo3d_render::{Context, Error, GpuMemoryBudget, ProcessMemoryLimit};

fn context(process_limit: Option<ProcessMemoryLimit>) -> Option<Context> {
    match Context::new_blocking(process_limit) {
        Ok(c) => Some(c),
        Err(e) if std::env::var("VKR_REQUIRE_GPU").is_err() => {
            eprintln!("no GPU, skipped: {e}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn profiles() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../spec/memory/devices");
    let mut found = Vec::new();
    for run in std::fs::read_dir(&root).expect("spec/memory/devices") {
        for file in std::fs::read_dir(run.unwrap().path()).unwrap() {
            let path = file.unwrap().path();
            if path.to_string_lossy().ends_with(".device-profile.json") {
                found.push(path);
            }
        }
    }
    assert!(
        !found.is_empty(),
        "no device profiles in {}",
        root.display()
    );
    found
}

fn number(profile: &serde_json::Value, pointer: &str) -> u64 {
    profile
        .pointer(pointer)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_else(|| panic!("a profile without {pointer}"))
}

/// Where wgpu's Metal backend puts a threshold: `budget / 100 * percent`.
fn wgpu_bytes(working_set: u64, percent: Option<u8>) -> u64 {
    working_set / 100 * u64::from(percent.unwrap())
}

#[test]
fn on_every_measured_iphone_the_budget_stops_below_where_ios_ended_the_app() {
    for path in profiles() {
        let profile: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let working_set = number(&profile, "/gpu/metal/recommendedMaxWorkingSetSize");
        let launch_estimate = number(&profile, "/limit/launchEstimateBytes");
        let ended_at = number(&profile, "/limit/lastFootprintBytes");
        let limit = ProcessMemoryLimit::from_bytes(launch_estimate);
        let budget = GpuMemoryBudget::new(working_set, limit).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();

        // The process limit is below Metal's figure on every iPhone measured, so it's the cap.
        assert_eq!(budget.cap, launch_estimate.min(working_set), "{name}");
        assert!(launch_estimate < working_set, "{name}");
        let creation = wgpu_bytes(working_set, budget.thresholds.for_resource_creation);
        let loss = wgpu_bytes(working_set, budget.thresholds.for_device_loss);
        // Never past 90 % and 96 % of the cap, and within one percent of the working set below
        // 90 % (plus wgpu's own rounding of the working set to whole hundredths, under 100
        // bytes a percent).
        assert!(creation * 100 <= budget.cap * 90, "{name}: {creation}");
        assert!(loss * 100 <= budget.cap * 96, "{name}: {loss}");
        assert!(
            creation + working_set / 100 + 100 * 90 > budget.cap * 90 / 100,
            "{name}: {creation}"
        );
        assert!(loss > creation, "{name}: {loss} <= {creation}");
        // And below the footprint at which iOS ended the probe.
        assert!(
            loss < ended_at,
            "{name}: device loss at {loss}, ended at {ended_at}"
        );
    }
}

#[test]
fn without_a_process_limit_metal_opens_at_90_and_96_percent() {
    let Some(context) = context(None) else { return };
    let Some(budget) = context.memory_budget() else {
        assert_ne!(context.gpu_facts().backend, wgpu::Backend::Metal);
        return;
    };
    assert!(budget.working_set > 0);
    assert_eq!(budget.cap, budget.working_set);
    assert_eq!(
        budget.thresholds.for_resource_creation,
        Some(RESOURCE_CREATION_PERCENT)
    );
    assert_eq!(budget.thresholds.for_device_loss, Some(DEVICE_LOSS_PERCENT));
}

/// A context whose cap is 1 byte: wgpu's thresholds at their floor, 1 % of the working set.
fn smallest_budget() -> Option<(Context, GpuMemoryBudget)> {
    if !cfg!(target_vendor = "apple") {
        return None;
    }
    let context = context(ProcessMemoryLimit::from_bytes(1))?;
    let budget = context.memory_budget().expect("a Metal budget");
    Some((context, budget))
}

#[test]
fn a_creation_past_the_threshold_is_out_of_memory() {
    let Some((context, budget)) = smallest_budget() else {
        return;
    };
    assert_eq!(budget.cap, 1);
    assert_eq!(budget.thresholds.for_resource_creation, Some(1));
    let past = wgpu_bytes(budget.working_set, budget.thresholds.for_resource_creation) + (1 << 20);
    assert!(past <= context.device().limits().max_buffer_size, "{past}");
    let made = context.checked(|| {
        context.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("past the budget"),
            size: past,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        })
    });
    assert!(matches!(made, Err(Error::OutOfMemory(_))), "{made:?}");
    // Below it, creations still succeed.
    let small = context.checked(|| {
        context.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("within the budget"),
            size: 1 << 20,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        })
    });
    assert!(small.is_ok(), "{small:?}");
}

#[test]
fn a_process_limit_is_refused_off_metal() {
    if cfg!(target_vendor = "apple") {
        return;
    }
    let made = Context::new_blocking(ProcessMemoryLimit::from_bytes(1 << 30));
    assert!(matches!(made, Err(Error::InvalidArgument(_))), "{made:?}");
}

#[test]
fn the_counters_follow_a_buffer() {
    let Some(context) = context(None) else { return };
    let before = context.gpu_memory();
    if cfg!(not(feature = "memory-counters")) {
        assert!(matches!(before, Err(Error::Unavailable(_))), "{before:?}");
        return;
    }
    let before = before.unwrap();
    let buffer = context.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("counted"),
        size: 1 << 20,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let alive = context.gpu_memory().unwrap();
    assert!(
        alive.buffers >= before.buffers + (1 << 20),
        "{before:?} then {alive:?}"
    );
    drop(buffer);
    context.wait_idle().unwrap();
    let after = context.gpu_memory().unwrap();
    assert!(after.buffers < alive.buffers, "{alive:?} then {after:?}");
}

#[test]
fn the_c_abi_takes_the_limit_and_reports_the_budget() {
    let zero = 0u64;
    let mut out = std::ptr::null_mut();
    assert_eq!(
        unsafe { vkr_context_create(&zero, &mut out) },
        VKR_ERR_INVALID_ARGUMENT
    );
    assert!(out.is_null());

    let half_a_gib = 1u64 << 29;
    let made = unsafe { vkr_context_create(&half_a_gib, &mut out) };
    if cfg!(not(target_vendor = "apple")) {
        // Off Metal a limit is refused, GPU or not.
        assert_eq!(made, VKR_ERR_INVALID_ARGUMENT);
        return;
    }
    if made != VKR_OK {
        assert!(
            std::env::var("VKR_REQUIRE_GPU").is_err(),
            "no context: {made}"
        );
        eprintln!("no GPU, skipped: {made}");
        return;
    }
    let mut budget = VkrMemoryBudget {
        working_set_bytes: 0,
        cap_bytes: 0,
        resource_creation_percent: 0,
        device_loss_percent: 0,
    };
    assert_eq!(
        unsafe { vkr_context_memory_budget(out, &mut budget) },
        VKR_OK
    );
    assert_eq!(budget.cap_bytes, half_a_gib.min(budget.working_set_bytes));
    assert!(budget.resource_creation_percent >= 1);
    assert!(budget.resource_creation_percent <= budget.device_loss_percent);
    unsafe { vkr_context_destroy(out) };
}
