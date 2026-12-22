// SPDX-License-Identifier: MPL-2.0
//! The print bed: the plate, its grid, and the build volume's edges.

use std::any::Any;

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::geometry::{self, BedStyle, ColoredVertex};
use crate::layer::{Bounds, FrameState, Layer, PipelineCache, depth_state, shader_module};
use crate::{Context, Error};

const SOURCE: &str = include_str!("../../shaders/bed.wgsl");
const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
const VERTICES: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<ColoredVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &ATTRIBUTES,
};

struct Pipelines {
    plate: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
}

/// A plate from the origin to `size` x and y, a grid every `grid_step` mm, and the volume's
/// edges `size` z tall, coloured by a [`BedStyle`].
pub struct BedLayer {
    plate: wgpu::Buffer,
    plate_count: u32,
    lines: wgpu::Buffer,
    line_count: u32,
    size: Vec3,
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipelines: PipelineCache<Pipelines>,
}

impl BedLayer {
    pub fn new(
        context: &Context,
        size: [f32; 3],
        grid_step: f32,
        style: &BedStyle,
    ) -> Result<BedLayer, Error> {
        let device = context.device();
        let (plate, plate_count, lines, line_count) =
            Self::buffers(context, size, grid_step, style)?;
        Ok(BedLayer {
            plate,
            plate_count,
            lines,
            line_count,
            size: Vec3::from_array(size),
            module: shader_module(context, "bed", SOURCE),
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("bed"),
                bind_group_layouts: &[Some(context.frame_layout())],
                immediate_size: 0,
            }),
            pipelines: PipelineCache::default(),
        })
    }

    /// New geometry and colours, keeping the pipelines: a style change (such as the volume
    /// turning red) costs a few hundred vertices, not a shader compile.
    pub fn set(
        &mut self,
        context: &Context,
        size: [f32; 3],
        grid_step: f32,
        style: &BedStyle,
    ) -> Result<(), Error> {
        (self.plate, self.plate_count, self.lines, self.line_count) =
            Self::buffers(context, size, grid_step, style)?;
        self.size = Vec3::from_array(size);
        Ok(())
    }

    fn buffers(
        context: &Context,
        size: [f32; 3],
        grid_step: f32,
        style: &BedStyle,
    ) -> Result<(wgpu::Buffer, u32, wgpu::Buffer, u32), Error> {
        let bed = geometry::bed(Vec3::from_array(size), grid_step, style);
        let device = context.device();
        let buffer = |label, data: &[ColoredVertex]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(data),
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let (plate, lines) =
            context.checked(|| (buffer("plate", &bed.plate), buffer("grid", &bed.lines)))?;
        Ok((plate, bed.plate.len() as u32, lines, bed.lines.len() as u32))
    }
}

impl Layer for BedLayer {
    fn bounds(&self) -> Option<Bounds> {
        Some(Bounds {
            min: Vec3::ZERO,
            max: self.size,
        })
    }

    fn draw(&mut self, frame: &FrameState<'_>, pass: &mut wgpu::RenderPass<'_>) {
        let (context, layout, module) = (frame.context, &self.layout, &self.module);
        let target = frame.target;
        let make = |label: &str, topology| {
            context
                .device()
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module,
                        entry_point: Some("colored_vertex"),
                        compilation_options: Default::default(),
                        buffers: &[Some(VERTICES)],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology,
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
                        entry_point: Some("colored_fragment"),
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
        };
        let pipelines = self.pipelines.get_or_make(target, || Pipelines {
            plate: make("plate", wgpu::PrimitiveTopology::TriangleList),
            lines: make("grid", wgpu::PrimitiveTopology::LineList),
        });
        pass.set_pipeline(&pipelines.plate);
        pass.set_vertex_buffer(0, self.plate.slice(..));
        pass.draw(0..self.plate_count, 0..1);
        pass.set_pipeline(&pipelines.lines);
        pass.set_vertex_buffer(0, self.lines.slice(..));
        pass.draw(0..self.line_count, 0..1);
    }

    fn gpu_bytes(&self) -> u64 {
        self.plate.size() + self.lines.size()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
