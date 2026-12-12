use crate::layout::{BlendMode, LoadedOutfit, MipLevel, PreparedLayer};
use crate::motion::{compute_layer_draw, MotionFrame};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::ffi::c_void;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Vertex {
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct LayerUniforms {
    mat_row0: [f32; 4], // [a, b, tx, viewport_w]
    mat_row1: [f32; 4], // [c, d, ty, viewport_h]
    rect: [f32; 4],     // [dx, dy, dw, dh]
    params: [f32; 4],   // [alpha, soft_bend, wind_phase, pin_top_v]
    deform: [f32; 4],   // [flutter_gain, 0, 0, 0]
}

struct MeshBuffers {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

struct GpuSprite {
    bind_group: wgpu::BindGroup,
    _texture: wgpu::Texture,
}

struct GpuLayer {
    prepared_index: usize,
    blend_mode: BlendMode,
    use_soft_mesh: bool,
    bind_group: wgpu::BindGroup,
    _texture: wgpu::Texture,
}

pub struct StageRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    texture_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline_normal: wgpu::RenderPipeline,
    pipeline_multiply: wgpu::RenderPipeline,
    pipeline_screen: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    uniform_stride: u32,
    uniform_staging: Vec<u8>,
    quad_mesh: MeshBuffers,
    soft_mesh: MeshBuffers,
    gpu_layers: Vec<GpuLayer>,
    mouth_sprites: HashMap<String, GpuSprite>,
    eye_sprites: HashMap<String, GpuSprite>,
    adapter_name: String,
    alpha_mode: wgpu::CompositeAlphaMode,
}

impl StageRenderer {
    /// Create a DX12 `wgpu` renderer bound directly to a Windows `IDCompositionVisual`.
    ///
    /// # Safety
    /// `visual_raw` must be a valid `IDCompositionVisual` pointer (`windows::core::Interface::as_raw`).
    pub unsafe fn new_from_composition_visual(
        visual_raw: *mut c_void,
        width: u32,
        height: u32,
        outfit: &LoadedOutfit,
    ) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..Default::default()
        });

        let surface = instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(visual_raw))
            .map_err(|e| format!("create_surface_unsafe failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .map_err(|e| format!("request_adapter failed: {e}"))?;

        let adapter_name = adapter.get_info().name;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("elaina-companion-stage-device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .unwrap_or(caps.formats[0]);

        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            caps.alpha_modes[0]
        };

        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("companion-stage-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("layer-uniform-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<LayerUniforms>() as u64,
                    ),
                },
                count: None,
            }],
        });

        let texture_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("layer-texture-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("companion-stage-pipeline-layout"),
            bind_group_layouts: &[&uniform_bgl, &texture_bgl],
            push_constant_ranges: &[],
        });

        let pipeline_normal = create_layer_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            "pipeline-normal",
        );
        let pipeline_multiply = create_layer_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Dst,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            "pipeline-multiply",
        );
        let pipeline_screen = create_layer_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::OneMinusSrc,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            "pipeline-screen",
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aniso-trilinear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });

        let min_align = device.limits().min_uniform_buffer_offset_alignment.max(256);
        let raw_size = std::mem::size_of::<LayerUniforms>() as u32;
        let uniform_stride = raw_size.div_ceil(min_align) * min_align;
        let layer_capacity = (outfit.layers.len() + 8).max(48);
        let uniform_total_bytes = uniform_stride as usize * layer_capacity;

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("layer-uniforms"),
            size: uniform_total_bytes as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("layer-uniform-bg"),
            layout: &uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<LayerUniforms>() as u64),
                }),
            }],
        });

        let quad_mesh = build_grid_mesh(&device, 1, 1, "quad-mesh");
        let soft_mesh = build_grid_mesh(&device, 6, 12, "soft-mesh-6x12");

        let (gpu_layers, mouth_sprites, eye_sprites) =
            upload_wgpu_outfit(&device, &queue, &texture_bgl, &sampler, outfit);

        Ok(Self {
            device,
            queue,
            surface,
            config,
            texture_bgl,
            sampler,
            pipeline_normal,
            pipeline_multiply,
            pipeline_screen,
            uniform_buffer,
            uniform_bind_group,
            uniform_stride,
            uniform_staging: vec![0u8; uniform_total_bytes],
            quad_mesh,
            soft_mesh,
            gpu_layers,
            mouth_sprites,
            eye_sprites,
            adapter_name,
            alpha_mode,
        })
    }

    pub fn reload_outfit(&mut self, outfit: &LoadedOutfit) {
        let (gpu_layers, mouth_sprites, eye_sprites) = upload_wgpu_outfit(
            &self.device,
            &self.queue,
            &self.texture_bgl,
            &self.sampler,
            outfit,
        );
        self.gpu_layers = gpu_layers;
        self.mouth_sprites = mouth_sprites;
        self.eye_sprites = eye_sprites;
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn alpha_mode(&self) -> wgpu::CompositeAlphaMode {
        self.alpha_mode
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.config.width == w && self.config.height == h {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn render_frame(&mut self, outfit: &LoadedOutfit, motion: &MotionFrame) -> Result<(), String> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(format!("surface acquire failed: {e}")),
        };

        let vw = self.config.width as f32;
        let vh = self.config.height as f32;
        let max_slots = self.uniform_staging.len() / self.uniform_stride as usize;

        enum DrawBind<'a> {
            Layer(&'a wgpu::BindGroup),
            Sprite(&'a wgpu::BindGroup),
        }
        let mut draw_items: Vec<(u32, BlendMode, bool, DrawBind<'_>)> =
            Vec::with_capacity(self.gpu_layers.len() + 2);
        let mut slot = 0usize;

        for gpu_layer in &self.gpu_layers {
            let layer = &outfit.layers[gpu_layer.prepared_index];
            let draw = compute_layer_draw(outfit, layer, motion, [0.0, 0.0, vw, vh]);
            if draw.alpha > 0.004 && slot < max_slots {
                let uniform = LayerUniforms {
                    mat_row0: [draw.matrix.a, draw.matrix.b, draw.matrix.tx, vw],
                    mat_row1: [draw.matrix.c, draw.matrix.d, draw.matrix.ty, vh],
                    rect: draw.rect,
                    params: [draw.alpha, draw.soft_bend, draw.wind_phase, draw.pin_top_v],
                    deform: [draw.flutter_gain, 0.0, 0.0, 0.0],
                };
                let offset = slot * self.uniform_stride as usize;
                let bytes = bytemuck::bytes_of(&uniform);
                self.uniform_staging[offset..offset + bytes.len()].copy_from_slice(bytes);
                let bg = draw
                    .eye_override_key
                    .and_then(|(var, is_left)| {
                        let side = if is_left { "left" } else { "right" };
                        self.eye_sprites.get(&format!("{var}:{side}")).map(|s| &s.bind_group)
                    })
                    .unwrap_or(&gpu_layer.bind_group);
                draw_items.push((
                    slot as u32 * self.uniform_stride,
                    gpu_layer.blend_mode,
                    gpu_layer.use_soft_mesh,
                    DrawBind::Layer(bg),
                ));
                slot += 1;
            }
            if let Some(overlay) = draw.mouth_overlay {
                if overlay.alpha > 0.004 && slot < max_slots {
                    if let Some(sprite) = self.mouth_sprites.get(overlay.variant_key) {
                        let uniform = LayerUniforms {
                            mat_row0: [overlay.matrix.a, overlay.matrix.b, overlay.matrix.tx, vw],
                            mat_row1: [overlay.matrix.c, overlay.matrix.d, overlay.matrix.ty, vh],
                            rect: overlay.rect,
                            params: [overlay.alpha, 0.0, 0.0, 0.0],
                            deform: [0.0; 4],
                        };
                        let offset = slot * self.uniform_stride as usize;
                        let bytes = bytemuck::bytes_of(&uniform);
                        self.uniform_staging[offset..offset + bytes.len()].copy_from_slice(bytes);
                        draw_items.push((
                            slot as u32 * self.uniform_stride,
                            BlendMode::Normal,
                            false,
                            DrawBind::Sprite(&sprite.bind_group),
                        ));
                        slot += 1;
                    }
                }
            }
        }
        self.queue
            .write_buffer(&self.uniform_buffer, 0, &self.uniform_staging);

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("companion-stage-encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("companion-stage-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            let mut active_blend: Option<BlendMode> = None;
            let mut active_soft: Option<bool> = None;

            for (dyn_offset, blend_mode, use_soft_mesh, bind) in draw_items {
                if active_blend != Some(blend_mode) {
                    let pipeline = match blend_mode {
                        BlendMode::Normal => &self.pipeline_normal,
                        BlendMode::Multiply => &self.pipeline_multiply,
                        BlendMode::Screen => &self.pipeline_screen,
                    };
                    pass.set_pipeline(pipeline);
                    active_blend = Some(blend_mode);
                }

                if active_soft != Some(use_soft_mesh) {
                    let mesh = if use_soft_mesh {
                        &self.soft_mesh
                    } else {
                        &self.quad_mesh
                    };
                    pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                    pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                    active_soft = Some(use_soft_mesh);
                }

                pass.set_bind_group(0, &self.uniform_bind_group, &[dyn_offset]);
                let bg = match bind {
                    DrawBind::Layer(bg) | DrawBind::Sprite(bg) => bg,
                };
                pass.set_bind_group(1, bg, &[]);
                let count = if use_soft_mesh {
                    self.soft_mesh.index_count
                } else {
                    self.quad_mesh.index_count
                };
                pass.draw_indexed(0..count, 0, 0..1);
            }
        }

        self.queue.submit(Some(encoder.finish()));
        frame.present();
        Ok(())
    }
}

fn create_layer_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2],
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn upload_wgpu_outfit(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    outfit: &LoadedOutfit,
) -> (Vec<GpuLayer>, HashMap<String, GpuSprite>, HashMap<String, GpuSprite>) {
    let mut gpu_layers = Vec::with_capacity(outfit.layers.len());
    for (idx, layer) in outfit.layers.iter().enumerate() {
        gpu_layers.push(upload_layer_texture(device, queue, layout, sampler, idx, layer));
    }
    let mut mouth_sprites = HashMap::with_capacity(outfit.mouth_variants.len());
    for (key, sprite) in &outfit.mouth_variants {
        mouth_sprites.insert(
            key.clone(),
            upload_wgpu_mips(device, queue, layout, sampler, &sprite.filename, &sprite.mips),
        );
    }
    let mut eye_sprites = HashMap::with_capacity(outfit.eye_variants.len());
    for (key, sprite) in &outfit.eye_variants {
        eye_sprites.insert(
            key.clone(),
            upload_wgpu_mips(device, queue, layout, sampler, &sprite.filename, &sprite.mips),
        );
    }
    (gpu_layers, mouth_sprites, eye_sprites)
}

fn upload_wgpu_mips(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    label: &str,
    mips: &[MipLevel],
) -> GpuSprite {
    let base = &mips[0];
    let mip_level_count = mips.len() as u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: base.width,
            height: base.height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    for (mip_level, mip) in mips.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: mip_level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &mip.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(mip.width * 4),
                rows_per_image: Some(mip.height),
            },
            wgpu::Extent3d {
                width: mip.width,
                height: mip.height,
                depth_or_array_layers: 1,
            },
        );
    }

    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    GpuSprite {
        bind_group,
        _texture: texture,
    }
}

fn upload_layer_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    prepared_index: usize,
    layer: &PreparedLayer,
) -> GpuLayer {
    let sprite = upload_wgpu_mips(device, queue, layout, sampler, &layer.name, &layer.mips);
    GpuLayer {
        prepared_index,
        blend_mode: layer.blend_mode,
        use_soft_mesh: layer.flags.use_soft_mesh,
        bind_group: sprite.bind_group,
        _texture: sprite._texture,
    }
}

fn build_grid_mesh(device: &wgpu::Device, cols: u16, rows: u16, label: &str) -> MeshBuffers {
    let mut vertices = Vec::with_capacity(((cols + 1) * (rows + 1)) as usize);
    for r in 0..=rows {
        let v = r as f32 / rows as f32;
        for c in 0..=cols {
            let u = c as f32 / cols as f32;
            vertices.push(Vertex { uv: [u, v] });
        }
    }
    let mut indices: Vec<u16> = Vec::with_capacity((cols * rows * 6) as usize);
    let stride = cols + 1;
    for r in 0..rows {
        for c in 0..cols {
            let i00 = r * stride + c;
            let i10 = i00 + 1;
            let i01 = (r + 1) * stride + c;
            let i11 = i01 + 1;
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }

    let vertex_bytes = bytemuck::cast_slice(&vertices);
    let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: vertex_bytes.len() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: true,
    });
    vertex_buffer
        .slice(..)
        .get_mapped_range_mut()
        .copy_from_slice(vertex_bytes);
    vertex_buffer.unmap();

    let index_bytes = bytemuck::cast_slice(&indices);
    let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: index_bytes.len() as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: true,
    });
    index_buffer
        .slice(..)
        .get_mapped_range_mut()
        .copy_from_slice(index_bytes);
    index_buffer.unmap();

    MeshBuffers {
        vertex_buffer,
        index_buffer,
        index_count: indices.len() as u32,
    }
}
