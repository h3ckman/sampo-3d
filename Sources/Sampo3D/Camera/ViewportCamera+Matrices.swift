// SPDX-License-Identifier: MPL-2.0
#if canImport(simd)
import simd

extension ViewportCamera {
    /// World-to-camera: the camera looks down its −Z axis with +Y up, as Metal and RealityKit
    /// cameras expect.
    public var viewMatrix: simd_float4x4 {
        let eye = position, right = self.right, up = self.up, forward = self.forward
        return simd_float4x4(rows: [
            SIMD4(right.x, right.y, right.z, -simd_dot(right, eye)),
            SIMD4(up.x, up.y, up.z, -simd_dot(up, eye)),
            SIMD4(-forward.x, -forward.y, -forward.z, simd_dot(forward, eye)),
            SIMD4(0, 0, 0, 1),
        ])
    }

    /// The camera's placement in the world (camera-to-world).
    public var transform: simd_float4x4 { viewMatrix.inverse }

    /// A right-handed perspective projection with Metal's 0…1 depth range.
    public func projectionMatrix(aspectRatio: Float, near: Float, far: Float) -> simd_float4x4 {
        let y = 1 / tan(verticalFieldOfView / 2)
        let x = y / max(aspectRatio, 1e-3)
        let z = far / (near - far)
        return simd_float4x4(rows: [
            SIMD4(x, 0, 0, 0),
            SIMD4(0, y, 0, 0),
            SIMD4(0, 0, z, z * near),
            SIMD4(0, 0, -1, 0),
        ])
    }
}
#endif
