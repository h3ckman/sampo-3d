// SPDX-License-Identifier: MPL-2.0
#if canImport(Sampo3DRenderFFI) && SAMPO3D_RENDER_METAL_DEVICE && canImport(Metal)
import Metal
import Sampo3DRenderFFI

extension RenderContext {
    /// The Metal device the renderer draws on; nil where the backend isn't Metal.
    ///
    /// Photo to 3D's decoder runs on it too, so set a Core ML model's
    /// `MLModelConfiguration.preferredMetalDevice` to it: the model's outputs then land on the
    /// device Sampo3D reads them on in place (h3ckman/sampo-3d#94).
    public var metalDevice: (any MTLDevice)? {
        guard let raw = vkr_context_metal_device(handle) else { return nil }
        return Unmanaged<AnyObject>.fromOpaque(raw).takeUnretainedValue() as? any MTLDevice
    }
}
#endif
