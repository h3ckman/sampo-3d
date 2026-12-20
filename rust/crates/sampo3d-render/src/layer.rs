// SPDX-License-Identifier: MPL-2.0
//! What a layer is: something a scene draws into the target's one render pass.

use std::any::Any;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::Context;

/// The frame uniform block, group 0 of every layer's shaders. Prepend it to a layer's WGSL.
pub const FRAME_WGSL: &str = include_str!("../shaders/frame.wgsl");

/// Where a layer draws in the pass. Within a stage, layers draw in the order they were added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// Depth-tested and depth-writing: the bed, meshes, G-code.
    Opaque,
    /// Blended over what's opaque: ghosts, highlights.
    Transparent,
    /// On top of everything: handles, guides.
    Overlay,
}

/// A box in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn union(self, other: Bounds) -> Bounds {
        Bounds {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }
}

/// The colour format and sample count a pass draws with: pipelines are made for these. The
/// depth format is always [`crate::DEPTH_FORMAT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TargetFormat {
    pub color: wgpu::TextureFormat,
    pub samples: u32,
}

/// The camera for this frame, as the platform's camera gave it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraState {
    pub view: Mat4,
    pub projection: Mat4,
    /// `projection * view`, narrowed to one pixel in the pick pass.
    pub view_projection: Mat4,
    pub eye: Vec3,
    /// The target's size in pixels.
    pub viewport: [f32; 2],
}

/// What a layer is handed while the target records a frame.
pub struct FrameState<'a> {
    pub context: &'a Context,
    pub target: TargetFormat,
    pub camera: CameraState,
    /// In the pick pass, `(layer slot + 1) << 24`: a layer writes `pick_base | its own id`
    /// (ids below 2^24). Zero in the colour pass.
    pub pick_base: u32,
}

impl FrameState<'_> {
    pub fn frame_layout(&self) -> &wgpu::BindGroupLayout {
        self.context.frame_layout()
    }
}

/// Something a scene draws: meshes, the bed, handles, G-code.
///
/// The target owns the surface, the pass, the depth buffer and the clear; it binds the frame
/// at group 0 before calling a layer. Layers keep their own buffers and per-frame uniforms
/// (several targets drawing one scene record and submit one after another, so that's safe)
/// and cache their pipelines per [`TargetFormat`].
pub trait Layer: Any + Send {
    fn stage(&self) -> Stage {
        Stage::Opaque
    }

    /// World bounds, for the home view and the far plane.
    fn bounds(&self) -> Option<Bounds> {
        None
    }

    /// Before the pass: compute passes and copies. Most layers do nothing.
    fn prepare(&mut self, _frame: &FrameState<'_>, _encoder: &mut wgpu::CommandEncoder) {}

    /// Records the layer's draws into the shared pass.
    fn draw(&mut self, frame: &FrameState<'_>, pass: &mut wgpu::RenderPass<'_>);

    /// Draws ids into the pick pass: an `R32Uint` id and an `Rgba32Float` world point, one
    /// sample, with depth. Layers that can't be picked do nothing.
    fn draw_ids(&mut self, _frame: &FrameState<'_>, _pass: &mut wgpu::RenderPass<'_>) {}

    /// Bytes this layer holds on the GPU.
    fn gpu_bytes(&self) -> u64 {
        0
    }

    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// Pipelines made once per target format.
pub struct PipelineCache<P> {
    entries: Vec<(TargetFormat, P)>,
}

impl<P> Default for PipelineCache<P> {
    fn default() -> Self {
        PipelineCache {
            entries: Vec::new(),
        }
    }
}

impl<P> PipelineCache<P> {
    pub fn get_or_make(&mut self, format: TargetFormat, make: impl FnOnce() -> P) -> &P {
        let index = match self.entries.iter().position(|(f, _)| *f == format) {
            Some(index) => index,
            None => {
                self.entries.push((format, make()));
                self.entries.len() - 1
            }
        };
        &self.entries[index].1
    }
}

/// The frame block's layout in memory (`FRAME_WGSL`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct FrameUniforms {
    pub view_projection: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub light: [f32; 4],
    pub viewport: [f32; 4],
    pub volume_min: [f32; 4],
    pub volume_max: [f32; 4],
}

impl FrameUniforms {
    pub(crate) fn new(camera: &CameraState, volume: Option<Bounds>) -> FrameUniforms {
        let world = camera.view.inverse();
        let back = world.z_axis.truncate();
        let right = world.x_axis.truncate();
        // A key light above, behind and a little right of the viewer, so the lit side faces them.
        let light = (back + right * 0.3 + Vec3::Z * 1.2).normalize();
        let (min, max, on) = volume.map_or((Vec3::ZERO, Vec3::ZERO, 0.0), |b| (b.min, b.max, 1.0));
        let [w, h] = camera.viewport;
        FrameUniforms {
            view_projection: camera.view_projection.to_cols_array_2d(),
            view: camera.view.to_cols_array_2d(),
            eye: camera.eye.extend(1.0).to_array(),
            light: light.extend(0.0).to_array(),
            viewport: [w, h, 1.0 / w.max(1.0), 1.0 / h.max(1.0)],
            volume_min: min.extend(on).to_array(),
            volume_max: max.extend(on).to_array(),
        }
    }
}

/// A depth state for layers' pipelines.
pub fn depth_state(write: bool, compare: wgpu::CompareFunction) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: crate::DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

/// A shader module from a layer's WGSL with the frame block in front.
pub fn shader_module(context: &Context, label: &str, source: &str) -> wgpu::ShaderModule {
    context
        .device()
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(format!("{FRAME_WGSL}\n{source}").into()),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_uniforms_match_the_shader_block() {
        assert_eq!(std::mem::size_of::<FrameUniforms>(), 208);
    }
}
