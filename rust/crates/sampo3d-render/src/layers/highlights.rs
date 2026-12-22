// SPDX-License-Identifier: MPL-2.0
//! Highlights: translucent triangles over the scene, such as a footprint on the bed or the
//! faces an object could lie flat on.

use std::any::Any;

use wgpu::util::DeviceExt;

use crate::geometry::ColoredVertex;
use crate::layer::{FrameState, Layer, PipelineCache, Stage, depth_state, shader_module};
use crate::{Context, Error};

const SOURCE: &str = include_str!("../../shaders/bed.wgsl");
const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
const VERTICES: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<ColoredVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &ATTRIBUTES,
};

/// Triangles with a colour per vertex (linear, straight alpha), blended over what's opaque
/// and hidden behind it, writing no depth. The platform replaces them whenever they change.
pub struct HighlightLayer {
    buffer: Option<wgpu::Buffer>,
    count: u32,
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipelines: PipelineCache<wgpu::RenderPipeline>,
}

impl HighlightLayer {
    pub fn new(context: &Context) -> HighlightLayer {
        HighlightLayer {
            buffer: None,
            count: 0,
            module: shader_module(context, "highlights", SOURCE),
            layout: context
                .device()
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("highlights"),
                    bind_group_layouts: &[Some(context.frame_layout())],
                    immediate_size: 0,
                }),
            pipelines: PipelineCache::default(),
        }
    }

    /// The triangles to draw, three vertices each: x, y, z in millimetres and r, g, b, a.
    /// A count that isn't a multiple of three is refused.
    pub fn set(&mut self, context: &Context, vertices: &[[f32; 7]]) -> Result<(), Error> {
        if !vertices.len().is_multiple_of(3) {
            return Err(Error::InvalidArgument(format!(
                "{} highlight vertices aren't whole triangles",
                vertices.len()
            )));
        }
        let data: Vec<ColoredVertex> = vertices
            .iter()
            .map(|v| ColoredVertex {
                position: [v[0], v[1], v[2]],
                color: [v[3], v[4], v[5], v[6]],
            })
            .collect();
        if data.is_empty() {
            self.buffer = None;
            self.count = 0;
            return Ok(());
        }
        let buffer = context.checked(|| {
            context
                .device()
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("highlights"),
                    contents: bytemuck::cast_slice(&data),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        })?;
        self.buffer = Some(buffer);
        self.count = data.len() as u32;
        Ok(())
    }
}

impl Layer for HighlightLayer {
    fn stage(&self) -> Stage {
        Stage::Transparent
    }

    fn draw(&mut self, frame: &FrameState<'_>, pass: &mut wgpu::RenderPass<'_>) {
        let Some(buffer) = &self.buffer else { return };
        let (context, layout, module, target) =
            (frame.context, &self.layout, &self.module, frame.target);
        let pipeline = self.pipelines.get_or_make(target, || {
            context
                .device()
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("highlights"),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module,
                        entry_point: Some("colored_vertex"),
                        compilation_options: Default::default(),
                        buffers: &[Some(VERTICES)],
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(depth_state(false, wgpu::CompareFunction::LessEqual)),
                    multisample: wgpu::MultisampleState {
                        count: target.samples,
                        ..Default::default()
                    },
                    fragment: Some(wgpu::FragmentState {
                        module,
                        entry_point: Some("colored_fragment"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: target.color,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        });
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..self.count, 0..1);
    }

    fn gpu_bytes(&self) -> u64 {
        self.buffer.as_ref().map_or(0, wgpu::Buffer::size)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
