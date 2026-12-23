// SPDX-License-Identifier: MPL-2.0
import Testing
import Sampo3DRender

@Suite("GPU facts")
struct GPUFactsTests {
    #if SAMPO3D_RENDER_GPU_FACTS
    /// The facts name the same GPU as the context's description, and give Metal's limits on
    /// Apple platforms. Skipped with a renderer library from before them.
    @Test func theFactsDescribeTheRenderersGPU() throws {
        guard let context = RenderContext.shared else { return }
        let facts = try context.gpuFacts()
        #expect(!facts.adapterName.isEmpty)
        #expect(context.adapterDescription.hasPrefix(facts.adapterName))
        #expect(facts.backend == .metal)
        #expect(facts.maxBufferSize > 0)
        #expect(facts.maxStorageBufferBindingSize > 0)
        // Every Apple GPU has 16-bit floats in shaders.
        #expect(facts.supportsShaderF16)
    }
    #endif
}
