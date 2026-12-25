use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};
use cgmath::{EuclideanSpace, Point3, Transform, Vector3};
use wgpu::util::StagingBelt;
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType,
    BlendState, BufferBindingType, BufferUsages, ColorTargetState, ColorWrites, CommandEncoder, CompareFunction, DepthBiasState,
    DepthStencilState, Device, FragmentState, MultisampleState, PipelineCompilationOptions, PipelineLayout, PipelineLayoutDescriptor,
    PrimitiveState, Queue, RenderPass, RenderPipeline, RenderPipelineDescriptor, ShaderModule, ShaderStages, StencilState, VertexState,
};

use crate::graphics::passes::{
    BindGroupCount, ColorAttachmentCount, DepthAttachmentCount, Drawer, ForwardRenderPassContext, RenderPassContext,
};
use crate::graphics::shader_compiler::ShaderCompiler;
use crate::graphics::{Buffer, Capabilities, GlobalContext, GroundQuadInstruction, Prepare, RenderInstruction, Texture};

const DRAWER_NAME: &str = "forward ground quad";
const INITIAL_INSTRUCTION_SIZE: usize = 64;

#[derive(Copy, Clone, Pod, Zeroable)]
#[repr(C)]
struct InstanceData {
    corners: [[f32; 4]; 4],
    color: [f32; 4],
}

/// Unlit, alpha-blended textured quads on the ground (navigation arrows and
/// destination marker, exe 0x658C20 / 0x658EB0), drawn back to front with no
/// culling as the exe's alpha list flush 0x4E9B80 draws them: on a map whose
/// RSW byte is 1 (0x4EA558) in two passes, pixels of alpha >= 0xF0 with depth
/// write (0x4EA5CF), then the rest with depth test only (0x4EA613); on every
/// other map once with depth test only (0x4EA770).
pub(crate) struct ForwardGroundQuadDrawer {
    instance_data_buffer: Buffer<InstanceData>,
    bind_group_layout: BindGroupLayout,
    bind_group: BindGroup,
    depth_pipeline: RenderPipeline,
    blend_pipeline: RenderPipeline,
    single_pipeline: RenderPipeline,
    two_pass_alpha: bool,
    instance_data: Vec<InstanceData>,
    /// Instruction indices, farthest first.
    draw_order: Vec<usize>,
}

impl Drawer<{ BindGroupCount::Two }, { ColorAttachmentCount::Three }, { DepthAttachmentCount::One }> for ForwardGroundQuadDrawer {
    type Context = ForwardRenderPassContext;
    type DrawData<'data> = &'data [GroundQuadInstruction];

    fn new(
        _capabilities: &Capabilities,
        device: &Device,
        _queue: &Queue,
        shader_compiler: &ShaderCompiler,
        global_context: &GlobalContext,
        render_pass_context: &Self::Context,
    ) -> Self {
        let shader_module = shader_compiler.create_shader_module("forward", "ground_quad");

        let instance_data_buffer = Buffer::with_capacity(
            device,
            format!("{DRAWER_NAME} instance data"),
            BufferUsages::COPY_DST | BufferUsages::STORAGE,
            (size_of::<InstanceData>() * INITIAL_INSTRUCTION_SIZE) as _,
        );

        let bind_group_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some(DRAWER_NAME),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(size_of::<InstanceData>() as _),
                },
                count: None,
            }],
        });

        let bind_group = Self::create_bind_group(device, &bind_group_layout, &instance_data_buffer);

        let pass_bind_group_layouts = Self::Context::bind_group_layout(device);

        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some(DRAWER_NAME),
            bind_group_layouts: &[
                Some(pass_bind_group_layouts[0]),
                Some(pass_bind_group_layouts[1]),
                Some(&bind_group_layout),
                Some(Texture::bind_group_layout(device)),
            ],
            immediate_size: 0,
        });

        let pipeline = |entry_point: &str, depth_write: bool| {
            Self::create_pipeline(
                device,
                global_context,
                render_pass_context,
                &pipeline_layout,
                &shader_module,
                entry_point,
                depth_write,
            )
        };
        let depth_pipeline = pipeline("fs_depth", true);
        let blend_pipeline = pipeline("fs_blend", false);
        let single_pipeline = pipeline("fs_single", false);

        Self {
            instance_data_buffer,
            bind_group_layout,
            bind_group,
            depth_pipeline,
            blend_pipeline,
            single_pipeline,
            two_pass_alpha: false,
            instance_data: Vec::default(),
            draw_order: Vec::default(),
        }
    }

    fn draw(&mut self, pass: &mut RenderPass<'_>, draw_data: Self::DrawData<'_>) {
        if self.draw_order.is_empty() {
            return;
        }

        let pipelines = match self.two_pass_alpha {
            true => [Some(&self.depth_pipeline), Some(&self.blend_pipeline)],
            false => [Some(&self.single_pipeline), None],
        };

        for pipeline in pipelines.into_iter().flatten() {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(2, &self.bind_group, &[]);

            let mut current_texture_id = None;

            for (instance, &index) in self.draw_order.iter().enumerate() {
                let texture = &draw_data[index].texture;

                if current_texture_id != Some(texture.get_id()) {
                    current_texture_id = Some(texture.get_id());
                    pass.set_bind_group(3, texture.get_bind_group(), &[]);
                }

                let instance = instance as u32;
                pass.draw(0..6, instance..instance + 1);
            }
        }
    }
}

impl Prepare for ForwardGroundQuadDrawer {
    fn prepare(&mut self, device: &Device, instructions: &RenderInstruction) {
        self.draw_order.clear();
        self.instance_data.clear();
        self.two_pass_alpha = instructions.two_pass_alpha;

        let quads = instructions.ground_quads;

        if quads.is_empty() {
            return;
        }

        let view = instructions.uniforms.view_matrix;
        // Left-handed view space: +z points away from the camera. Moving a point
        // by `-depth_offset` along view z is moving it toward the camera.
        let view_forward = Vector3::new(view.x.z, view.y.z, view.z.z);
        let view_depth = |quad: &GroundQuadInstruction| {
            let centre = Point3::centroid(&quad.corners);
            view.transform_point(centre).z - quad.depth_offset
        };

        // Back to front (farthest first).
        self.draw_order.extend(0..quads.len());
        self.draw_order
            .sort_by(|&a, &b| view_depth(&quads[b]).total_cmp(&view_depth(&quads[a])));

        for &index in &self.draw_order {
            let quad = &quads[index];
            let offset = view_forward * quad.depth_offset;

            self.instance_data.push(InstanceData {
                corners: quad.corners.map(|corner| (corner - offset).to_homogeneous().into()),
                color: quad.color.components_linear(),
            });
        }

        if self.instance_data_buffer.reserve(device, self.instance_data.len()) {
            self.bind_group = Self::create_bind_group(device, &self.bind_group_layout, &self.instance_data_buffer);
        }
    }

    fn upload(&mut self, device: &Device, staging_belt: &mut StagingBelt, command_encoder: &mut CommandEncoder) {
        self.instance_data_buffer
            .write(device, staging_belt, command_encoder, &self.instance_data);
    }
}

impl ForwardGroundQuadDrawer {
    /// One pass of the flush: `fs_depth` (alpha >= 0xF0, depth write) or
    /// `fs_blend` (alpha < 0xF0, no depth write), or the single pass
    /// `fs_single` (every pixel, no depth write).
    fn create_pipeline(
        device: &Device,
        global_context: &GlobalContext,
        render_pass_context: &ForwardRenderPassContext,
        pipeline_layout: &PipelineLayout,
        shader_module: &ShaderModule,
        entry_point: &str,
        depth_write: bool,
    ) -> RenderPipeline {
        let color_attachment_formats = render_pass_context.color_attachment_formats();

        device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(DRAWER_NAME),
            layout: Some(pipeline_layout),
            vertex: VertexState {
                module: shader_module,
                entry_point: Some("vs_main"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: shader_module,
                entry_point: Some(entry_point),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[
                    // Premultiplied texture * premultiplied colour, so this equals SRCALPHA / INVSRCALPHA on straight alpha.
                    Some(ColorTargetState {
                        format: color_attachment_formats[0],
                        blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    }),
                    Some(ColorTargetState {
                        format: color_attachment_formats[1],
                        blend: None,
                        write_mask: ColorWrites::empty(),
                    }),
                    Some(ColorTargetState {
                        format: color_attachment_formats[2],
                        blend: None,
                        write_mask: ColorWrites::empty(),
                    }),
                ],
            }),
            primitive: PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            multisample: MultisampleState {
                count: global_context.msaa.sample_count(),
                ..Default::default()
            },
            depth_stencil: Some(DepthStencilState {
                format: render_pass_context.depth_attachment_output_format()[0],
                depth_write_enabled: Some(depth_write),
                // Reversed Z: the exe's D3D default LESSEQUAL.
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            cache: None,
            multiview_mask: None,
        })
    }

    fn create_bind_group(device: &Device, bind_group_layout: &BindGroupLayout, instance_data_buffer: &Buffer<InstanceData>) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some(DRAWER_NAME),
            layout: bind_group_layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: instance_data_buffer.as_entire_binding(),
            }],
        })
    }
}
