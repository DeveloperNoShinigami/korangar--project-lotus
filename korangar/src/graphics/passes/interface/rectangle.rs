use std::num::{NonZeroU32, NonZeroU64};
use std::ops::Range;
use std::sync::Arc;

use bumpalo::Bump;
use bytemuck::{Pod, Zeroable};
use hashbrown::HashMap;
use wgpu::util::StagingBelt;
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource,
    BindingType, BlendState, BufferBindingType, BufferUsages, ColorTargetState, ColorWrites, CommandEncoder, CompareFunction,
    DepthStencilState, Device, FragmentState, MultisampleState, PipelineCompilationOptions, PipelineLayoutDescriptor, Queue, RenderPass, RenderPipeline, RenderPipelineDescriptor,
    ShaderStages, TextureSampleType, TextureView, TextureViewDimension, VertexState,
};

use crate::graphics::passes::{
    BindGroupCount, ColorAttachmentCount, DepthAttachmentCount, Drawer, InterfaceRenderPassContext, RenderPassContext,
};
use crate::graphics::shader_compiler::ShaderCompiler;
use crate::graphics::{
    BindlessSupport, Buffer, Capabilities, GlobalContext, InterfaceRectangleInstruction, Prepare, RenderInstruction, Texture,
};

const DRAWER_NAME: &str = "interface rectangle";
const INITIAL_INSTRUCTION_SIZE: usize = 1024;

#[derive(Copy, Clone, Pod, Zeroable)]
#[repr(C)]
struct InstanceData {
    color: [f32; 4],
    corner_diameter: [f32; 4],
    screen_clip: [f32; 4],
    shadow_color: [f32; 4],
    shadow_padding: [f32; 4],
    screen_position: [f32; 2],
    screen_size: [f32; 2],
    texture_position: [f32; 2],
    texture_size: [f32; 2],
    rectangle_type: u32,
    texture_index: i32,
    layer: u32,
    padding: f32,
}

pub(crate) struct InterfaceRectangleDrawer {
    bindless_support: bool,
    solid_pixel_texture: Arc<Texture>,
    instance_data_buffer: Buffer<InstanceData>,
    bind_group_layout: BindGroupLayout,
    bind_group: BindGroup,
    pipeline: RenderPipeline,
    /// Writes the colour key marks of one window (`fs_mark`).
    mark_pipeline: RenderPipeline,
    /// The instance ranges of the colour keyed windows, in draw order.
    keyed_windows: Vec<Range<u32>>,
    draw_count: usize,
    instance_data: Vec<InstanceData>,
    bump: Bump,
    lookup: HashMap<u64, i32>,
}

impl Drawer<{ BindGroupCount::One }, { ColorAttachmentCount::One }, { DepthAttachmentCount::One }> for InterfaceRectangleDrawer {
    type Context = InterfaceRenderPassContext;
    type DrawData<'data> = &'data [InterfaceRectangleInstruction];

    fn new(
        capabilities: &Capabilities,
        device: &Device,
        _queue: &Queue,
        shader_compiler: &ShaderCompiler,
        global_context: &GlobalContext,
        render_pass_context: &Self::Context,
    ) -> Self {
        let shader_module = if capabilities.bindless_support() == BindlessSupport::Full {
            shader_compiler.create_shader_module("interface", "rectangle_bindless")
        } else {
            shader_compiler.create_shader_module("interface", "rectangle")
        };

        let instance_data_buffer = Buffer::with_capacity(
            device,
            format!("{DRAWER_NAME} instance data"),
            BufferUsages::COPY_DST | BufferUsages::STORAGE,
            (size_of::<InstanceData>() * INITIAL_INSTRUCTION_SIZE) as _,
        );

        let bind_group_layout = if capabilities.bindless_support() == BindlessSupport::Full {
            device.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: Some(DRAWER_NAME),
                entries: &[
                    BindGroupLayoutEntry {
                        binding: 0,
                        visibility: ShaderStages::VERTEX_FRAGMENT,
                        ty: BindingType::Buffer {
                            ty: BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: NonZeroU64::new(size_of::<InstanceData>() as _),
                        },
                        count: None,
                    },
                    BindGroupLayoutEntry {
                        binding: 1,
                        visibility: ShaderStages::FRAGMENT,
                        ty: BindingType::Texture {
                            sample_type: TextureSampleType::Float { filterable: true },
                            view_dimension: TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    BindGroupLayoutEntry {
                        binding: 2,
                        visibility: ShaderStages::FRAGMENT,
                        ty: BindingType::Texture {
                            sample_type: TextureSampleType::Float { filterable: true },
                            view_dimension: TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: NonZeroU32::new(capabilities.get_max_texture_binding_array_count()),
                    },
                ],
            })
        } else {
            device.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: Some(DRAWER_NAME),
                entries: &[
                    BindGroupLayoutEntry {
                        binding: 0,
                        visibility: ShaderStages::VERTEX_FRAGMENT,
                        ty: BindingType::Buffer {
                            ty: BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: NonZeroU64::new(size_of::<InstanceData>() as _),
                        },
                        count: None,
                    },
                    BindGroupLayoutEntry {
                        binding: 1,
                        visibility: ShaderStages::FRAGMENT,
                        ty: BindingType::Texture {
                            sample_type: TextureSampleType::Float { filterable: true },
                            view_dimension: TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            })
        };

        let bind_group = if capabilities.bindless_support() == BindlessSupport::Full {
            Self::create_bind_group_bindless(
                device,
                &bind_group_layout,
                &instance_data_buffer,
                global_context.solid_pixel_texture.get_texture_view(),
                &[global_context.solid_pixel_texture.get_texture_view()],
            )
        } else {
            Self::create_bind_group(
                device,
                &bind_group_layout,
                &instance_data_buffer,
                global_context.solid_pixel_texture.get_texture_view(),
            )
        };

        let pass_bind_group_layouts = Self::Context::bind_group_layout(device);

        let bind_group_layouts: &[Option<&BindGroupLayout>] = if capabilities.bindless_support() == BindlessSupport::Full {
            &[Some(pass_bind_group_layouts[0]), Some(&bind_group_layout)]
        } else {
            &[
                Some(pass_bind_group_layouts[0]),
                Some(&bind_group_layout),
                Some(Texture::bind_group_layout(device)),
            ]
        };

        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some(DRAWER_NAME),
            bind_group_layouts,
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(DRAWER_NAME),
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader_module,
                entry_point: Some("vs_main"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &shader_module,
                entry_point: Some("fs_main"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState {
                    format: render_pass_context.color_attachment_formats()[0],
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::default(),
                })],
            }),
            primitive: Default::default(),
            multisample: MultisampleState::default(),
            // Skips a window's own fragments where its colour key mark is.
            depth_stencil: Some(DepthStencilState {
                format: render_pass_context.depth_attachment_output_format()[0],
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::NotEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            cache: None,
            multiview_mask: None,
        });

        let mark_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(DRAWER_NAME),
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader_module,
                entry_point: Some("vs_main"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &shader_module,
                entry_point: Some("fs_mark"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState {
                    format: render_pass_context.color_attachment_formats()[0],
                    blend: None,
                    write_mask: ColorWrites::empty(),
                })],
            }),
            primitive: Default::default(),
            multisample: MultisampleState::default(),
            depth_stencil: Some(DepthStencilState {
                format: render_pass_context.depth_attachment_output_format()[0],
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            cache: None,
            multiview_mask: None,
        });

        Self {
            bindless_support: capabilities.bindless_support() == BindlessSupport::Full,
            solid_pixel_texture: global_context.solid_pixel_texture.clone(),
            instance_data_buffer,
            bind_group_layout,
            bind_group,
            pipeline,
            mark_pipeline,
            keyed_windows: Vec::new(),
            draw_count: 0,
            instance_data: Vec::default(),
            bump: Bump::default(),
            lookup: HashMap::default(),
        }
    }

    fn draw(&mut self, pass: &mut RenderPass<'_>, draw_data: Self::DrawData<'_>) {
        if self.draw_count == 0 {
            return;
        }

        pass.set_bind_group(1, &self.bind_group, &[]);

        if !self.bindless_support {
            pass.set_bind_group(2, self.solid_pixel_texture.get_bind_group(), &[]);
        }

        // Each colour keyed window first marks its keyed pixels, then draws without them (0x4D2980).
        let mut drawn = 0;
        let mut current_texture_id = self.solid_pixel_texture.get_id();

        for window in self.keyed_windows.iter() {
            self.draw_range(pass, draw_data, &mut current_texture_id, false, drawn..window.start);
            self.draw_range(pass, draw_data, &mut current_texture_id, true, window.clone());
            self.draw_range(pass, draw_data, &mut current_texture_id, false, window.clone());
            drawn = window.end;
        }

        self.draw_range(pass, draw_data, &mut current_texture_id, false, drawn..self.draw_count as u32);
    }
}

impl Prepare for InterfaceRectangleDrawer {
    fn prepare(&mut self, device: &Device, instructions: &RenderInstruction) {
        self.draw_count = instructions.interface.len();
        self.keyed_windows.clear();

        if self.draw_count == 0 {
            return;
        }

        let Some(font_map_texture) = instructions.font_map_texture else {
            return;
        };

        self.instance_data.clear();

        if self.bindless_support {
            self.bump.reset();
            self.lookup.clear();

            let mut texture_views = Vec::with_capacity_in(self.draw_count, &self.bump);

            for instruction in instructions.interface.iter() {
                match instruction {
                    InterfaceRectangleInstruction::Solid {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        corner_diameter,
                        shadow_color,
                        shadow_padding,
                    } => {
                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: (*corner_diameter).into(),
                            screen_clip: (*screen_clip).into(),
                            shadow_color: (*shadow_color).into(),
                            shadow_padding: shadow_padding.components(),
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: [0.0, 0.0],
                            texture_size: [1.0, 1.0],
                            rectangle_type: 0,
                            texture_index: 0,
                            layer: 0,
                            padding: 0.0,
                        });
                    }
                    InterfaceRectangleInstruction::Sprite {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        corner_diameter,
                        texture,
                        smooth,
                        grey,
                        mirror,
                    } => {
                        let rectangle_type = match *grey {
                            1 => 5,
                            2 => 6,
                            _ if *smooth => 1,
                            _ => 2,
                        };

                        let mut texture_index = texture_views.len() as i32;
                        let id = texture.get_id();
                        let potential_index = self.lookup.get(&id);

                        if let Some(potential_index) = potential_index {
                            texture_index = *potential_index;
                        } else {
                            self.lookup.insert(id, texture_index);
                            texture_views.push(texture.get_texture_view());
                        }

                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: (*corner_diameter).into(),
                            screen_clip: (*screen_clip).into(),
                            shadow_color: [0.0, 0.0, 0.0, 0.0],
                            shadow_padding: [0.0, 0.0, 0.0, 0.0],
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: if *mirror { [1.0, 0.0] } else { [0.0, 0.0] },
                            texture_size: if *mirror { [-1.0, 1.0] } else { [1.0, 1.0] },
                            rectangle_type,
                            texture_index,
                            layer: 0,
                            padding: 0.0,
                        });
                    }
                    InterfaceRectangleInstruction::Sdf {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        corner_diameter,
                        texture,
                    } => {
                        let mut texture_index = texture_views.len() as i32;
                        let id = texture.get_id();
                        let potential_index = self.lookup.get(&id);

                        if let Some(potential_index) = potential_index {
                            texture_index = *potential_index;
                        } else {
                            self.lookup.insert(id, texture_index);
                            texture_views.push(texture.get_texture_view());
                        }

                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: (*corner_diameter).into(),
                            screen_clip: (*screen_clip).into(),
                            shadow_color: [0.0, 0.0, 0.0, 0.0],
                            shadow_padding: [0.0, 0.0, 0.0, 0.0],
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: [0.0, 0.0],
                            texture_size: [1.0, 1.0],
                            rectangle_type: 3,
                            texture_index,
                            layer: 0,
                            padding: 0.0,
                        });
                    }
                    InterfaceRectangleInstruction::Text {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        texture_position,
                        texture_size,
                    } => {
                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: [0.0, 0.0, 0.0, 0.0],
                            screen_clip: (*screen_clip).into(),
                            shadow_color: [0.0, 0.0, 0.0, 0.0],
                            shadow_padding: [0.0, 0.0, 0.0, 0.0],
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: (*texture_position).into(),
                            texture_size: (*texture_size).into(),
                            rectangle_type: 4,
                            texture_index: 0,
                            layer: 0,
                            padding: 0.0,
                        });
                    }
                }
            }

            if texture_views.is_empty() {
                texture_views.push(self.solid_pixel_texture.get_texture_view());
            }

            self.instance_data_buffer.reserve(device, self.instance_data.len());
            self.bind_group = Self::create_bind_group_bindless(
                device,
                &self.bind_group_layout,
                &self.instance_data_buffer,
                font_map_texture.get_texture_view(),
                &texture_views,
            );
            drop(texture_views);
            self.mark_keyed_windows(instructions);
        } else {
            for instruction in instructions.interface.iter() {
                match instruction {
                    InterfaceRectangleInstruction::Solid {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        corner_diameter,
                        shadow_color,
                        shadow_padding,
                    } => {
                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: (*corner_diameter).into(),
                            screen_clip: (*screen_clip).into(),
                            shadow_color: (*shadow_color).into(),
                            shadow_padding: shadow_padding.components(),
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: [0.0, 0.0],
                            texture_size: [1.0, 1.0],
                            rectangle_type: 0,
                            texture_index: 0,
                            layer: 0,
                            padding: 0.0,
                        });
                    }

                    InterfaceRectangleInstruction::Sprite {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        corner_diameter,
                        texture: _,
                        smooth,
                        grey,
                        mirror,
                    } => {
                        let rectangle_type = match *grey {
                            1 => 5,
                            2 => 6,
                            _ if *smooth => 1,
                            _ => 2,
                        };

                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: (*corner_diameter).into(),
                            screen_clip: (*screen_clip).into(),
                            shadow_color: [0.0, 0.0, 0.0, 0.0],
                            shadow_padding: [0.0, 0.0, 0.0, 0.0],
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: if *mirror { [1.0, 0.0] } else { [0.0, 0.0] },
                            texture_size: if *mirror { [-1.0, 1.0] } else { [1.0, 1.0] },
                            rectangle_type,
                            texture_index: 0,
                            layer: 0,
                            padding: 0.0,
                        });
                    }
                    InterfaceRectangleInstruction::Sdf {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        corner_diameter,
                        texture: _,
                    } => {
                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: (*corner_diameter).into(),
                            screen_clip: (*screen_clip).into(),
                            shadow_color: [0.0, 0.0, 0.0, 0.0],
                            shadow_padding: [0.0, 0.0, 0.0, 0.0],
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: [0.0, 0.0],
                            texture_size: [1.0, 1.0],
                            rectangle_type: 3,
                            texture_index: 0,
                            layer: 0,
                            padding: 0.0,
                        });
                    }
                    InterfaceRectangleInstruction::Text {
                        screen_position,
                        screen_size,
                        screen_clip,
                        color,
                        texture_position,
                        texture_size,
                    } => {
                        self.instance_data.push(InstanceData {
                            color: color.components_linear(),
                            corner_diameter: [0.0, 0.0, 0.0, 0.0],
                            screen_clip: (*screen_clip).into(),
                            shadow_color: [0.0, 0.0, 0.0, 0.0],
                            shadow_padding: [0.0, 0.0, 0.0, 0.0],
                            screen_position: (*screen_position).into(),
                            screen_size: (*screen_size).into(),
                            texture_position: (*texture_position).into(),
                            texture_size: (*texture_size).into(),
                            rectangle_type: 4,
                            texture_index: 0,
                            layer: 0,
                            padding: 0.0,
                        });
                    }
                }
            }

            self.mark_keyed_windows(instructions);
            self.instance_data_buffer.reserve(device, self.instance_data.len());
            self.bind_group = Self::create_bind_group(
                device,
                &self.bind_group_layout,
                &self.instance_data_buffer,
                font_map_texture.get_texture_view(),
            );
        }
    }

    fn upload(&mut self, device: &Device, staging_belt: &mut StagingBelt, command_encoder: &mut CommandEncoder) {
        self.instance_data_buffer
            .write(device, staging_belt, command_encoder, &self.instance_data);
    }
}

impl InterfaceRectangleDrawer {
    /// Gives each colour keyed window its own layer (1..), see `layer_depth` in `interface.slang`.
    fn mark_keyed_windows(&mut self, instructions: &RenderInstruction) {
        for (range, keyed) in instructions.interface_windows {
            if *keyed && range.end <= self.instance_data.len() {
                let layer = self.keyed_windows.len() as u32 + 1;
                self.instance_data[range.clone()].iter_mut().for_each(|data| data.layer = layer);
                self.keyed_windows.push(range.start as u32..range.end as u32);
            }
        }
    }

    fn draw_range(
        &self,
        pass: &mut RenderPass<'_>,
        draw_data: &[InterfaceRectangleInstruction],
        current_texture_id: &mut u64,
        mark: bool,
        range: Range<u32>,
    ) {
        if range.is_empty() {
            return;
        }

        pass.set_pipeline(if mark { &self.mark_pipeline } else { &self.pipeline });

        if self.bindless_support {
            pass.draw(0..6, range);
            return;
        }

        for index in range {
            match &draw_data[index as usize] {
                InterfaceRectangleInstruction::Sprite { texture, .. } | InterfaceRectangleInstruction::Sdf { texture, .. }
                    if texture.get_id() != *current_texture_id =>
                {
                    *current_texture_id = texture.get_id();
                    pass.set_bind_group(2, texture.get_bind_group(), &[]);
                }
                _ => {}
            }

            pass.draw(0..6, index..index + 1);
        }
    }

    fn create_bind_group_bindless(
        device: &Device,
        bind_group_layout: &BindGroupLayout,
        instance_data_buffer: &Buffer<InstanceData>,

        msdf_font_map: &TextureView,
        texture_views: &[&TextureView],
    ) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some(DRAWER_NAME),
            layout: bind_group_layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: instance_data_buffer.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(msdf_font_map),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureViewArray(texture_views),
                },
            ],
        })
    }

    fn create_bind_group(
        device: &Device,
        bind_group_layout: &BindGroupLayout,
        instance_data_buffer: &Buffer<InstanceData>,
        msdf_font_map: &TextureView,
    ) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some(DRAWER_NAME),
            layout: bind_group_layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: instance_data_buffer.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(msdf_font_map),
                },
            ],
        })
    }
}
