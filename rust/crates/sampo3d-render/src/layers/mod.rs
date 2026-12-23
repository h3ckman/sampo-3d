// SPDX-License-Identifier: MPL-2.0
//! The layers Sampo3D draws itself: the bed, meshes, highlights, handles, G-code.

mod bed;
pub mod gcode;
mod handles;
mod highlights;
mod meshes;

pub use bed::BedLayer;
pub use gcode::GCodeLayer;
pub use handles::{HandleLayer, HandleShape};
pub use highlights::HighlightLayer;
pub use meshes::{MeshLayer, PreparedMesh};

use bytemuck::{Pod, Zeroable};
use glam::Mat4;

use crate::Context;

/// One object's uniforms (`objects.wgsl`'s `Object`), at a 256-byte stride so one buffer
/// serves every object with dynamic offsets.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct ObjectUniforms {
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 4],
    pub color: [f32; 4],
    pub flags: u32,
    pub id: u32,
    pub pad: [u32; 2],
}

impl ObjectUniforms {
    pub fn new(model: Mat4, color: [f32; 4], flags: u32, id: u32) -> ObjectUniforms {
        ObjectUniforms {
            model: model.to_cols_array_2d(),
            normal: model.inverse().transpose().to_cols_array_2d(),
            color,
            flags,
            id,
            pad: [0; 2],
        }
    }
}

/// Dynamic uniform offsets must be multiples of 256 on every backend.
pub(crate) const OBJECT_STRIDE: u64 = 256;

/// The per-object uniforms of a layer (group 1), grown as objects are added.
pub(crate) struct ObjectSlots {
    pub layout: wgpu::BindGroupLayout,
    buffer: wgpu::Buffer,
    pub group: wgpu::BindGroup,
    bytes: Vec<u8>,
}

impl ObjectSlots {
    pub fn new(context: &Context) -> ObjectSlots {
        let layout = context
            .device()
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("objects"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let (buffer, group) = Self::make(context, &layout, OBJECT_STRIDE * 16);
        ObjectSlots {
            layout,
            buffer,
            group,
            bytes: Vec::new(),
        }
    }

    fn make(
        context: &Context,
        layout: &wgpu::BindGroupLayout,
        size: u64,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = context.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("objects"),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = context
            .device()
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("objects"),
                layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<ObjectUniforms>() as u64),
                    }),
                }],
            });
        (buffer, group)
    }

    /// Writes every slot's uniforms for this frame.
    pub fn upload(
        &mut self,
        context: &Context,
        slots: impl Iterator<Item = (usize, ObjectUniforms)>,
    ) {
        self.bytes.clear();
        for (slot, uniforms) in slots {
            let at = slot * OBJECT_STRIDE as usize;
            if self.bytes.len() < at + OBJECT_STRIDE as usize {
                self.bytes.resize(at + OBJECT_STRIDE as usize, 0);
            }
            self.bytes[at..at + std::mem::size_of::<ObjectUniforms>()]
                .copy_from_slice(bytemuck::bytes_of(&uniforms));
        }
        if self.bytes.is_empty() {
            return;
        }
        if self.bytes.len() as u64 > self.buffer.size() {
            (self.buffer, self.group) = Self::make(
                context,
                &self.layout,
                (self.bytes.len() as u64).next_power_of_two(),
            );
        }
        context.queue().write_buffer(&self.buffer, 0, &self.bytes);
    }

    pub fn offset(slot: usize) -> u32 {
        (slot as u64 * OBJECT_STRIDE) as u32
    }
}

/// The `Object` block of `objects.wgsl`, group 1.
pub(crate) const OBJECTS_WGSL: &str = include_str!("../../shaders/objects.wgsl");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_uniforms_fit_their_stride() {
        assert_eq!(std::mem::size_of::<ObjectUniforms>(), 160);
        assert!(std::mem::size_of::<ObjectUniforms>() as u64 <= OBJECT_STRIDE);
    }
}
