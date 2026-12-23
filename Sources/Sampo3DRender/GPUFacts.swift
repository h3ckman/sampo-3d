// SPDX-License-Identifier: MPL-2.0
#if canImport(Sampo3DRenderFFI)
import Sampo3DRenderFFI

/// What the GPU offers, as the renderer opened it (forge's 3D memory plan, question 1): what a
/// budget needs to know before it sizes a buffer, and what the memory probe records.
public struct GPUFacts: Hashable, Sendable {
    /// The graphics API wgpu drives the GPU through.
    public enum Backend: String, Hashable, Sendable {
        case noop, vulkan, metal, dx12, gl, browserWebGPU
    }

    /// The adapter's name, such as "Apple M3 Max".
    public var adapterName: String
    public var backend: Backend
    /// The largest buffer the renderer's device may make, in bytes.
    public var maxBufferSize: UInt64
    /// The largest storage buffer a shader may bind, in bytes.
    public var maxStorageBufferBindingSize: UInt64
    /// Whether the adapter supports 16-bit floats in shaders (wgpu's `SHADER_F16`).
    public var shaderF16: Bool
}

extension RenderContext {
    /// What this context's GPU offers. Fails only when the renderer does: a backend it doesn't
    /// know is a `RenderError`, never a guess.
    public func gpuFacts() throws -> GPUFacts {
        var facts = VkrGpuFacts()
        try RenderError.check(vkr_context_gpu_facts(handle, &facts))
        let name = withUnsafeBytes(of: facts.adapter_name) { bytes in
            String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
        }
        let backend: GPUFacts.Backend
        switch facts.backend {
        case UInt32(VKR_BACKEND_NOOP): backend = .noop
        case UInt32(VKR_BACKEND_VULKAN): backend = .vulkan
        case UInt32(VKR_BACKEND_METAL): backend = .metal
        case UInt32(VKR_BACKEND_DX12): backend = .dx12
        case UInt32(VKR_BACKEND_GL): backend = .gl
        case UInt32(VKR_BACKEND_BROWSER_WEBGPU): backend = .browserWebGPU
        default:
            throw RenderError(code: VKR_ERR_INTERNAL, message: "unknown backend \(facts.backend)")
        }
        return GPUFacts(adapterName: name, backend: backend, maxBufferSize: facts.max_buffer_size,
                        maxStorageBufferBindingSize: facts.max_storage_buffer_binding_size,
                        shaderF16: facts.shader_f16)
    }
}
#endif
