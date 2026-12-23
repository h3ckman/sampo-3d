// SPDX-License-Identifier: MPL-2.0
//! What the GPU offers, through the C ABI: `vkr_context_gpu_facts` (forge's 3D memory plan,
//! question 1's `GPUFacts`), for budgets and for the sample app's memory probe.

use std::ffi::c_char;

use super::{guarded, invalid};
use crate::Context;

/// The graphics API wgpu drives the GPU through, as `VKRGpuFacts.backend` names it. The values
/// are fixed: a new backend gets the next number, and none is ever renumbered or reused.
pub const VKR_BACKEND_NOOP: u32 = 0;
pub const VKR_BACKEND_VULKAN: u32 = 1;
pub const VKR_BACKEND_METAL: u32 = 2;
pub const VKR_BACKEND_DX12: u32 = 3;
pub const VKR_BACKEND_GL: u32 = 4;
pub const VKR_BACKEND_BROWSER_WEBGPU: u32 = 5;

/// What the GPU offers, as the renderer opened it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkrGpuFacts {
    /// The adapter's name, NUL-terminated, cut at a character boundary to fit.
    pub adapter_name: [c_char; 128],
    /// A `VKR_BACKEND_*` value.
    pub backend: u32,
    /// The largest buffer the renderer's device may make, in bytes.
    pub max_buffer_size: u64,
    /// The largest storage buffer a shader may bind, in bytes.
    pub max_storage_buffer_binding_size: u64,
    /// Whether the adapter supports 16-bit floats in shaders (`SHADER_F16`).
    pub supports_shader_f16: bool,
}

fn backend_code(backend: wgpu::Backend) -> u32 {
    match backend {
        wgpu::Backend::Noop => VKR_BACKEND_NOOP,
        wgpu::Backend::Vulkan => VKR_BACKEND_VULKAN,
        wgpu::Backend::Metal => VKR_BACKEND_METAL,
        wgpu::Backend::Dx12 => VKR_BACKEND_DX12,
        wgpu::Backend::Gl => VKR_BACKEND_GL,
        wgpu::Backend::BrowserWebGpu => VKR_BACKEND_BROWSER_WEBGPU,
    }
}

/// Fills `out` with what the context's GPU offers.
///
/// # Safety
/// `context` came from `vkr_context_create`; `out` is a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_gpu_facts(
    context: *const Context,
    out: *mut VkrGpuFacts,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        let facts = context.gpu_facts();
        let mut name = [0 as c_char; 128];
        // Cut at a character boundary, leaving room for the NUL.
        let mut end = facts.adapter_name.len().min(name.len() - 1);
        while !facts.adapter_name.is_char_boundary(end) {
            end -= 1;
        }
        for (slot, byte) in name.iter_mut().zip(&facts.adapter_name.as_bytes()[..end]) {
            *slot = *byte as c_char;
        }
        *out = VkrGpuFacts {
            adapter_name: name,
            backend: backend_code(facts.backend),
            max_buffer_size: facts.max_buffer_size,
            max_storage_buffer_binding_size: facts.max_storage_buffer_binding_size,
            supports_shader_f16: facts.supports_shader_f16,
        };
        Ok(())
    })
}
