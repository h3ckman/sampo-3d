// SPDX-License-Identifier: MPL-2.0
//! What the GPU offers (`Context::gpu_facts`, `vkr_context_gpu_facts`). Needs a GPU: without
//! one the tests pass with a note, or fail with VKR_REQUIRE_GPU=1.

use sampo3d_render::Context;
use sampo3d_render::ffi::facts::{
    VKR_BACKEND_METAL, VKR_BACKEND_VULKAN, VkrGpuFacts, vkr_context_gpu_facts,
};
use sampo3d_render::ffi::{VKR_ERR_INVALID_ARGUMENT, VKR_OK};

fn context() -> Option<Context> {
    match Context::new_blocking(None) {
        Ok(c) => Some(c),
        Err(e) if std::env::var("VKR_REQUIRE_GPU").is_err() => {
            eprintln!("no GPU, skipped: {e}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn the_facts_describe_the_renderers_device() {
    let Some(context) = context() else { return };
    let facts = context.gpu_facts();
    assert!(!facts.adapter_name.is_empty());
    assert_eq!(
        facts.max_buffer_size,
        context.device().limits().max_buffer_size
    );
    assert!(
        facts.max_storage_buffer_binding_size <= facts.max_buffer_size.max(u64::from(u32::MAX))
    );
    assert!(
        context
            .adapter_description()
            .starts_with(&facts.adapter_name)
    );
}

#[test]
fn the_c_abi_gives_the_same_facts() {
    let Some(context) = context() else { return };
    let facts = context.gpu_facts();
    let mut out = VkrGpuFacts {
        adapter_name: [0; 128],
        backend: u32::MAX,
        max_buffer_size: 0,
        max_storage_buffer_binding_size: 0,
        supports_shader_f16: false,
    };
    assert_eq!(unsafe { vkr_context_gpu_facts(&context, &mut out) }, VKR_OK);
    let name: Vec<u8> = out
        .adapter_name
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    assert!(facts.adapter_name.as_bytes().starts_with(&name) && !name.is_empty());
    assert_eq!(out.max_buffer_size, facts.max_buffer_size);
    assert_eq!(
        out.max_storage_buffer_binding_size,
        facts.max_storage_buffer_binding_size
    );
    assert_eq!(out.supports_shader_f16, facts.supports_shader_f16);
    // Metal on Apple platforms, Vulkan elsewhere (lavapipe on Linux CI).
    let expected = if cfg!(target_vendor = "apple") {
        VKR_BACKEND_METAL
    } else {
        VKR_BACKEND_VULKAN
    };
    assert_eq!(out.backend, expected);
    // A null context or out pointer is an error, not a crash.
    assert_eq!(
        unsafe { vkr_context_gpu_facts(std::ptr::null(), &mut out) },
        VKR_ERR_INVALID_ARGUMENT
    );
    assert_eq!(
        unsafe { vkr_context_gpu_facts(&context, std::ptr::null_mut()) },
        VKR_ERR_INVALID_ARGUMENT
    );
}
