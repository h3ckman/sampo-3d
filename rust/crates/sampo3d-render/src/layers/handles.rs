// SPDX-License-Identifier: MPL-2.0
//! Handles: shapes the platform places each frame, drawn over everything.

use std::any::Any;

use glam::Mat4;
use wgpu::util::DeviceExt;

use super::{OBJECTS_WGSL, ObjectSlots, ObjectUniforms};
use crate::Context;
use crate::geometry::{self, LitVertex};
use crate::layer::{FrameState, Layer, PipelineCache, Stage, depth_state, shader_module};

const SOURCE: &str = include_str!("../../shaders/handles.wgsl");
const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
const VERTICES: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<LitVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &ATTRIBUTES,
};

/// The shapes handles are drawn with, each of unit size about the origin.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleShape {
    /// Along +X, from −0.5 to 0.5.
    Arrow = 0,
    /// Radius 1 in the XY plane.
    Ring = 1,
    /// Radius 0.5.
    Sphere = 2,
    /// Along +X from −0.5 to 0.5, radius 0.5.
    Cylinder = 3,
    /// Along +X: the base, radius 0.5, at −0.5 and the tip at 0.5.
    Cone = 4,
    /// From −0.5 to 0.5.
    Cube = 5,
    /// Radius 1 about +Z, a round tube of radius 0.035.
    Torus = 6,
}

struct Shape {
    buffer: wgpu::Buffer,
    count: u32,
}

/// Handles placed by the platform's tool each frame (it knows their touch targets), shaded
/// flat, on top of the scene: their depth is squeezed in front of everything else, so they
/// hide each other properly but nothing in the scene hides them.
pub struct HandleLayer {
    shapes: [Shape; 7],
    handles: Vec<(HandleShape, Mat4, [f32; 4])>,
    slots: ObjectSlots,
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipelines: PipelineCache<wgpu::RenderPipeline>,
}

impl HandleLayer {
    pub fn new(context: &Context) -> HandleLayer {
        let device = context.device();
        let shape = |label, vertices: Vec<LitVertex>| Shape {
            buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            count: vertices.len() as u32,
        };
        let slots = ObjectSlots::new(context);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("handles"),
            bind_group_layouts: &[Some(context.frame_layout()), Some(&slots.layout)],
            immediate_size: 0,
        });
        HandleLayer {
            shapes: [
                shape("arrow", geometry::arrow()),
                shape("ring", geometry::ring()),
                shape("sphere", geometry::sphere()),
                shape("cylinder", geometry::cylinder()),
                shape("cone", geometry::cone()),
                shape("cube", geometry::cube()),
                shape("torus", geometry::torus()),
            ],
            handles: Vec::new(),
            slots,
            module: shader_module(context, "handles", &format!("{OBJECTS_WGSL}\n{SOURCE}")),
            layout,
            pipelines: PipelineCache::default(),
        }
    }

    /// The handles to draw: each a shape placed by a column-major matrix, with a colour.
    pub fn set(&mut self, handles: &[(HandleShape, [f32; 16], [f32; 4])]) {
        self.handles = handles
            .iter()
            .map(|&(shape, m, color)| (shape, Mat4::from_cols_array(&m), color))
            .collect();
    }
}

impl Layer for HandleLayer {
    fn stage(&self) -> Stage {
        Stage::Overlay
    }

    fn draw(&mut self, frame: &FrameState<'_>, pass: &mut wgpu::RenderPass<'_>) {
        if self.handles.is_empty() {
            return;
        }
        let context = frame.context;
        self.slots.upload(
            context,
            self.handles
                .iter()
                .enumerate()
                .map(|(k, &(_, m, color))| (k, ObjectUniforms::new(m, color, 0, 0))),
        );
        let (layout, module, target) = (&self.layout, &self.module, frame.target);
        let pipeline = self.pipelines.get_or_make(target, || {
            context
                .device()
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("handles"),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module,
                        entry_point: Some("handle_vertex"),
                        compilation_options: Default::default(),
                        buffers: &[Some(VERTICES)],
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
                    multisample: wgpu::MultisampleState {
                        count: target.samples,
                        ..Default::default()
                    },
                    fragment: Some(wgpu::FragmentState {
                        module,
                        entry_point: Some("handle_fragment"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: target.color,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        });
        pass.set_pipeline(pipeline);
        for (k, (shape, _, _)) in self.handles.iter().enumerate() {
            let shape = &self.shapes[*shape as usize];
            pass.set_bind_group(1, &self.slots.group, &[ObjectSlots::offset(k)]);
            pass.set_vertex_buffer(0, shape.buffer.slice(..));
            pass.draw(0..shape.count, 0..1);
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
