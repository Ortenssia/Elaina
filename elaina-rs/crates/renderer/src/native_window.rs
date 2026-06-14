//! Real native sprite window backed by `winit` + `wgpu`.
//!
//! The caller supplies an approved cache-v3 root. This module compiles the
//! open render bundle, uploads its PNG layers, and presents them in authored
//! z-order. Rendering is event-driven: a static scene presents on creation,
//! resize, or surface recovery rather than continuously polling.

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use elaina_render_bundle::{load_and_compile, CharacterRenderBundle};
use elaina_render_protocol::command::{
    AppendSpeechSegment, BeginSpeech, CommitSpeech, LoadCharacter, PlayMotion, RequestMetrics,
    SetGazeTarget, SetMood, SetOutfit, StopSpeech,
};
use elaina_render_protocol::event::{
    Event, Metrics, PresentationLayoutChanged, SpeechLifecycle, SpeechProgress, SpeechSegment,
};
use elaina_render_protocol::snapshot::{CharacterLayoutSnapshot, PresentationLayoutSnapshot};
use futures::executor::block_on;
use image::ImageReader;
use thiserror::Error;
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

use crate::input::{CanvasPoint, DragPolicy, DragState, HitTester, InputEvent, NodeAlphaMask};
use crate::platform::{derive_capability_snapshot, DisplaySession, GpuBackend};
use crate::platform_audio::{resolve_audio_resource, NativeAudioPlayer};
use crate::platform_input::GlobalPointer;
use crate::text::{rasterize_bubble, Bubble, BubbleBitmap, BubbleKind};
use crate::{animation, audio};

const INPUT_POLL_INTERVAL: Duration = Duration::from_millis(33);

const SHADER: &str = r#"
struct View {
    canvas_surface: vec4<f32>,
    character_motion: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var layer_texture: texture_2d<f32>;
@group(0) @binding(2) var layer_sampler: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) opacity: f32,
    @location(3) character_motion: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) opacity: f32,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let canvas = view.canvas_surface.xy;
    let surface = view.canvas_surface.zw;
    let scale = min(surface.x / canvas.x, surface.y / canvas.y) * 0.96;
    let offset = (surface - canvas * scale) * 0.5;
    let center = canvas * 0.5;
    let animated = center
        + (input.position - center) * view.character_motion.z
        + view.character_motion.xy;
    let scene_position = mix(input.position, animated, input.character_motion);
    let pixel = offset + scene_position * scale;
    let ndc = vec2<f32>(
        pixel.x / surface.x * 2.0 - 1.0,
        1.0 - pixel.y / surface.y * 2.0
    );
    var output: VertexOutput;
    output.position = vec4<f32>(ndc, 0.0, 1.0);
    output.uv = input.uv;
    output.opacity = input.opacity;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let color = textureSample(layer_texture, layer_sampler, input.uv);
    // Source textures are uploaded premultiplied (see premultiply_rgba_in_place
    // and the bubble rasterizer), so the sampled RGB is already scaled by alpha.
    // Apply only the per-node opacity and return premultiplied output to match
    // PREMULTIPLIED_ALPHA_BLENDING and the Multiply pipeline's blend factors.
    return vec4<f32>(color.rgb * input.opacity, color.a * input.opacity);
}
"#;

#[derive(Debug, Error)]
pub enum NativeWindowError {
    #[error("render bundle: {0}")]
    Bundle(#[from] elaina_render_bundle::BundleError),
    #[error("window/event loop: {0}")]
    EventLoop(String),
    #[error("GPU initialization: {0}")]
    Gpu(String),
    #[error("texture `{path}`: {message}")]
    Texture { path: PathBuf, message: String },
}

/// Convert a straight-alpha RGBA8 buffer to premultiplied-alpha in place.
///
/// Each RGB channel is multiplied by its alpha (`round(r * a / 255)`) so that
/// linear texture filtering no longer averages the RGB of fully-transparent
/// edge texels (which PNG encoders often leave black) into opaque neighbours.
/// Fully transparent pixels become `(0,0,0,0)`; fully opaque pixels are
/// unchanged. The alpha channel itself is untouched, so hit-mask extraction
/// from the same buffer is unaffected.
fn premultiply_rgba_in_place(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha == 0 {
            pixel[0] = 0;
            pixel[1] = 0;
            pixel[2] = 0;
        } else if alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * alpha + 127) / 255).min(255) as u8;
            }
        }
    }
}

/// Low-frequency semantic commands delivered by the process host to the
/// renderer-owned window event loop.
#[derive(Debug, Clone)]
pub enum NativeWindowCommand {
    ApplySceneSnapshot {
        envelope_sequence: u64,
        snapshot: elaina_render_protocol::snapshot::SceneSnapshot,
    },
    LoadCharacter(LoadCharacter),
    SetOutfit(SetOutfit),
    SetMood(SetMood),
    SetVisibility(bool),
    SetLayout(elaina_render_protocol::command::SetLayout),
    SetPresentationLayout(elaina_render_protocol::snapshot::PresentationLayoutSnapshot),
    SetGazeTarget(SetGazeTarget),
    PlayMotion(PlayMotion),
    BeginSpeech(BeginSpeech),
    AppendSpeechSegment(AppendSpeechSegment),
    CommitSpeech(CommitSpeech),
    StopSpeech(StopSpeech),
    ShowBubble(elaina_render_protocol::command::ShowBubble),
    HideBubble,
    SetPlatformMode(String),
    RequestMetrics(RequestMetrics),
    Shutdown(String),
}

/// Native-window lifecycle events emitted back to the embedding process host.
pub trait NativeWindowEventSink: Send + Sync + 'static {
    fn ready(&self, _capabilities: &elaina_render_protocol::event::CapabilitySnapshot) {}
    fn character_loaded(&self, _bundle_root: &Path, _node_count: u32, _texture_count: u32) {}
    fn scene_applied(&self, _sequence: u64) {}
    fn input(&self, _event: &InputEvent) {}
    fn protocol_event(&self, _event: Event) {}
    fn fault(&self, _message: &str, _recoverable: bool) {}
    fn shutdown(&self, _reason: &str) {}
}

#[derive(Default)]
struct NullEventSink;

impl NativeWindowEventSink for NullEventSink {}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
    opacity: f32,
    character_motion: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ViewUniform {
    canvas_surface: [f32; 4],
    character_motion: [f32; 4],
}

struct Sprite {
    vertex_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    id: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    depth: f64,
    opacity: f32,
    blend_mode: elaina_render_bundle::BlendMode,
}

struct GpuRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    view_buffer: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Per-blend-mode pipeline map. Non-Normal modes currently use the Normal
    /// blend state until the renderer owns an offscreen character-composition
    /// pass; applying them directly against a transparent swapchain uses the
    /// desktop as the backdrop and corrupts production layers.
    pipelines: std::collections::HashMap<elaina_render_bundle::BlendMode, wgpu::RenderPipeline>,
    sprites: Vec<Sprite>,
    bubble: Option<Sprite>,
    bubble_bitmap: Option<BubbleBitmap>,
    presentation_layout: PresentationLayoutSnapshot,
    /// Transformed mouth sprite rect in canvas pixels, refreshed each
    /// `update_motion`. Used to size and place the procedural cavity.
    mouth_bounds: Option<[f32; 4]>,
    /// Transformed face sprite rect for face-relative mouth sizing.
    face_bounds: Option<[f32; 4]>,
    /// Latest smoothed mouth-open amount (0..1) from the audio clock.
    mouth_open: f32,
    /// Latest mood string so the rasterizer can shape the lip corners.
    mood: String,
    /// Per-frame procedural mouth cavity sprite, rebuilt before the
    /// render pass while the mouth is open. None when mouth_open<=0.05.
    mouth_cavity: Option<Sprite>,
    /// Cached procedural mood overlay (blush/anger/tear), rebuilt only
    /// when the mood changes. Positioned at the face rect.
    mood_overlay: Option<Sprite>,
    /// Cache key for mood_overlay; None means not yet built.
    mood_overlay_mood: Option<String>,
    present_count: u64,
    capabilities: elaina_render_protocol::event::CapabilitySnapshot,
}

impl GpuRenderer {
    async fn new(
        window: Arc<Window>,
        cache_dir: &Path,
        bundle: &CharacterRenderBundle,
    ) -> Result<(Self, HitTester), NativeWindowError> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: preferred_backends(),
            flags: wgpu::InstanceFlags::empty(),
            ..Default::default()
        });
        let surface = instance
            .create_surface(window)
            .map_err(|error| NativeWindowError::Gpu(error.to_string()))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .map_err(|error| NativeWindowError::Gpu(error.to_string()))?;
        let platform_capabilities = derive_capability_snapshot(
            DisplaySession::detect(),
            Some(map_backend(adapter.get_info().backend)),
        );
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("elaina-native-renderer"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|error| NativeWindowError::Gpu(error.to_string()))?;

        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or_else(|| NativeWindowError::Gpu("surface exposes no formats".into()))?;
        let alpha_mode = select_transparent_alpha_mode(&capabilities.alpha_modes).ok_or_else(|| {
            NativeWindowError::Gpu(format!(
                "surface does not support premultiplied transparent compositing; available alpha modes: {:?}",
                capabilities.alpha_modes
            ))
        })?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let view_uniform = ViewUniform {
            canvas_surface: [
                bundle.manifest.canvas_width as f32,
                bundle.manifest.canvas_height as f32,
                config.width as f32,
                config.height as f32,
            ],
            character_motion: [0.0, 0.0, 1.0, 0.0],
        };
        let view_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("elaina-view-uniform"),
            contents: bytemuck::bytes_of(&view_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("elaina-sprite-bind-group-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("elaina-sprite-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("elaina-sprite-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        let mut pipelines = std::collections::HashMap::<
            elaina_render_bundle::BlendMode,
            wgpu::RenderPipeline,
        >::new();
        for mode in [
            elaina_render_bundle::BlendMode::Normal,
            elaina_render_bundle::BlendMode::Multiply,
            elaina_render_bundle::BlendMode::Screen,
            elaina_render_bundle::BlendMode::Darken,
            elaina_render_bundle::BlendMode::Lighten,
        ] {
            let label = format!("elaina-sprite-pipeline-{:?}", mode);
            let blend = blend_state_for(mode);
            pipelines.insert(
                mode,
                make_sprite_pipeline(&device, &shader, &pipeline_layout, format, &label, blend),
            );
        }

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("elaina-layer-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut nodes: Vec<_> = bundle.nodes.iter().filter(|node| node.visible).collect();
        nodes.sort_by_key(|node| node.z_index);
        let mut sprites = Vec::with_capacity(nodes.len());
        let mut alpha_masks = Vec::with_capacity(nodes.len());
        for node in nodes {
            let page = bundle
                .texture_atlas_pages
                .iter()
                .find(|page| page.page_id == node.layer.page_id)
                .ok_or_else(|| {
                    NativeWindowError::Gpu(format!("missing page {}", node.layer.page_id))
                })?;
            let texture_path = resolve_texture_path(cache_dir, &page.reference);
            let decoded = ImageReader::open(&texture_path)
                .map_err(|error| NativeWindowError::Texture {
                    path: texture_path.clone(),
                    message: error.to_string(),
                })?
                .decode()
                .map_err(|error| NativeWindowError::Texture {
                    path: texture_path.clone(),
                    message: error.to_string(),
                })?
                .into_rgba8();
            let dimensions = decoded.dimensions();
            // Premultiply alpha in place before GPU upload. Source PNGs store
            // straight alpha; linear texture filtering of straight-alpha texels
            // blends the (often black) RGB of fully-transparent edge pixels into
            // opaque neighbours, producing visible dark fringes at silhouettes.
            // Storing premultiplied alpha makes the fragment shader a plain
            // opacity scale and keeps Multiply/blend math correct. The companion
            // NodeAlphaMask is built from the same bytes below and only reads
            // the alpha channel, so premultiplication does not affect hit tests.
            let mut rgba_bytes = decoded.into_raw();
            premultiply_rgba_in_place(&mut rgba_bytes);
            if let Some(mask) =
                NodeAlphaMask::from_rgba8(node.id.clone(), dimensions.0, dimensions.1, &rgba_bytes)
            {
                alpha_masks.push(mask);
            }
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&node.id),
                size: wgpu::Extent3d {
                    width: dimensions.0,
                    height: dimensions.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &rgba_bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * dimensions.0),
                    rows_per_image: Some(dimensions.1),
                },
                wgpu::Extent3d {
                    width: dimensions.0,
                    height: dimensions.1,
                    depth_or_array_layers: 1,
                },
            );
            let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("elaina-sprite-bind-group-{}", node.id)),
                layout: &bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: view_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            let x = node.layer.x as f32;
            let y = node.layer.y as f32;
            let right = x + node.layer.width as f32;
            let bottom = y + node.layer.height as f32;
            let opacity = node.opacity.clamp(0.0, 1.0) as f32;
            let vertices = [
                Vertex {
                    position: [x, y],
                    uv: [0.0, 0.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [right, y],
                    uv: [1.0, 0.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [right, bottom],
                    uv: [1.0, 1.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [x, y],
                    uv: [0.0, 0.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [right, bottom],
                    uv: [1.0, 1.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [x, bottom],
                    uv: [0.0, 1.0],
                    opacity,
                    character_motion: 1.0,
                },
            ];
            let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("elaina-sprite-vertices-{}", node.id)),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            sprites.push(Sprite {
                vertex_buffer,
                bind_group,
                id: node.id.clone(),
                x: node.layer.x as f32,
                y: node.layer.y as f32,
                width: node.layer.width as f32,
                height: node.layer.height as f32,
                depth: node.layer.depth.unwrap_or(0.5),
                opacity,
                blend_mode: node.blend_mode,
            });
        }

        // Identify the mouth and face sprites by name so the procedural
        // cavity can be sized face-relative and placed at the mouth rect.
        let face_bounds = sprites.iter().find_map(|s| {
            let n = s.id.to_lowercase();
            if n.contains("face") || n.contains("脸") {
                Some([s.x, s.y, s.width, s.height])
            } else {
                None
            }
        });

        Ok((
            Self {
                surface,
                device,
                queue,
                config,
                view_buffer,
                bind_group_layout,
                sampler,
                pipelines,
                sprites,
                bubble: None,
                bubble_bitmap: None,
                presentation_layout: PresentationLayoutSnapshot::default(),
                mouth_bounds: None,
                face_bounds,
                mouth_open: 0.0,
                mood: String::new(),
                mouth_cavity: None,
                mood_overlay: None,
                mood_overlay_mood: None,
                present_count: 0,
                capabilities: platform_capabilities,
            },
            HitTester::from_bundle_with_alpha(bundle, alpha_masks),
        ))
    }

    fn resize(&mut self, width: u32, height: u32, canvas: [f32; 2]) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.queue.write_buffer(
            &self.view_buffer,
            0,
            bytemuck::bytes_of(&ViewUniform {
                canvas_surface: [canvas[0], canvas[1], width as f32, height as f32],
                character_motion: character_motion(&self.presentation_layout.character),
            }),
        );
    }

    fn set_presentation_layout(&mut self, layout: PresentationLayoutSnapshot, canvas: [f32; 2]) {
        self.presentation_layout = layout;
        self.queue.write_buffer(
            &self.view_buffer,
            0,
            bytemuck::bytes_of(&ViewUniform {
                canvas_surface: [
                    canvas[0],
                    canvas[1],
                    self.config.width as f32,
                    self.config.height as f32,
                ],
                character_motion: character_motion(&self.presentation_layout.character),
            }),
        );
        self.rebuild_bubble(canvas);
    }

    fn update_motion(
        &mut self,
        canvas: [f32; 2],
        parameters: &animation::Parameters,
        time_s: f64,
        mood: &str,
        active_motion: &str,
        motion_elapsed: f64,
        motion_duration: f64,
        mouth_visual: f32,
    ) {
        self.queue.write_buffer(
            &self.view_buffer,
            0,
            bytemuck::bytes_of(&ViewUniform {
                canvas_surface: [
                    canvas[0],
                    canvas[1],
                    self.config.width as f32,
                    self.config.height as f32,
                ],
                character_motion: character_motion(&self.presentation_layout.character),
            }),
        );

        const HEAD_KEYWORDS: &[&str] = &[
            "face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear", "ears", "nose", "mouth",
            "cheek", "blush", "眼", "眉", "嘴", "鼻", "脸", "耳",
        ];
        const BODY_KEYWORDS: &[&str] = &[
            "neck",
            "topwear",
            "bottomwear",
            "legwear",
            "footwear",
            "handwear",
            "objects",
            "body",
            "torso",
            "arm",
            "hand",
            "leg",
            "脖",
            "颈",
            "衣",
            "裙",
            "腿",
            "脚",
            "鞋",
            "手",
            "身体",
        ];

        let mut face_depth = 0.3568f64;
        let mut body_depth = 0.55f64;
        for sprite in &self.sprites {
            let name_lower = sprite.id.to_lowercase();
            if name_lower.contains("face") || name_lower.contains("脸") {
                face_depth = sprite.depth;
                break;
            }
        }
        for sprite in &self.sprites {
            let name_lower = sprite.id.to_lowercase();
            if name_lower.contains("topwear") || name_lower.contains("衣") {
                body_depth = sprite.depth;
                break;
            }
        }

        let breath_phase = time_s * (std::f64::consts::TAU / 3.8);
        let smooth_wave =
            (breath_phase.sin() * 0.82 + (breath_phase * 2.0 + 0.8).sin() * 0.18) as f32;
        let breath_offset = 1.05 * smooth_wave;
        let breath_expand = smooth_wave.max(0.0);

        let cycle = 4.2 + 0.12;
        let blink_duration_s = 0.12;

        let t_l = time_s.rem_euclid(cycle) / cycle;
        let phase_l = t_l * cycle;
        let blink_left_scale = if phase_l < blink_duration_s {
            let progress = phase_l / blink_duration_s;
            let closed = (progress * std::f64::consts::PI).sin().powf(0.72);
            (1.0 - 0.90 * closed) as f32
        } else {
            1.0
        };

        let t_r = (time_s + blink_duration_s * 0.15).rem_euclid(cycle) / cycle;
        let phase_r = t_r * cycle;
        let blink_right_scale = if phase_r < blink_duration_s {
            let progress = phase_r / blink_duration_s;
            let closed = (progress * std::f64::consts::PI).sin().powf(0.72);
            (1.0 - 0.90 * closed) as f32
        } else {
            1.0
        };

        let gaze_x = parameters.get(animation::param::GAZE_X) as f32;
        let gaze_y = parameters.get(animation::param::GAZE_Y) as f32;

        let mut head_x = 0.0f32;
        let mut head_y = 0.0f32;
        let mut body_y = 0.0f32;
        if motion_elapsed >= 0.0 && motion_elapsed < motion_duration {
            let progress = motion_elapsed / motion_duration.max(0.01);
            let pulse = (progress * std::f64::consts::PI).sin() * (1.0 - 0.18 * progress);
            let mg = active_motion;

            if mg == "Tap" {
                head_y = -4.5 * pulse as f32;
                body_y = -1.8 * pulse as f32;
            } else if mg == "Flick" {
                let sway = (progress * std::f64::consts::PI * 2.0 * 1.15).sin();
                head_x = 4.2 * sway as f32 * pulse as f32;
                head_y = -1.3 * pulse as f32;
            } else if mg.starts_with("action_wave") {
                let wave = (progress * std::f64::consts::PI * 3.0).sin();
                head_x = 3.0 * wave as f32 * pulse as f32;
                head_y = -1.0 * pulse as f32;
            } else if mg.starts_with("action_nod") {
                head_y = -3.5 * (1.0 - (progress * 2.0 - 1.0).abs()) as f32 * 2.0;
            } else if mg.starts_with("action_shake") {
                let shake = (progress * std::f64::consts::PI * 6.0).sin();
                head_x = 2.5 * shake as f32 * pulse as f32;
            } else if mg.starts_with("action_") || mg.starts_with("expr_") {
                head_y = -2.0 * pulse as f32;
                body_y = -0.6 * pulse as f32;
            } else {
                head_y = -1.2 * pulse as f32;
                body_y = -0.4 * pulse as f32;
            }
        }

        for sprite in &self.sprites {
            let name_lower = sprite.id.to_lowercase();

            let shift_depth = if name_lower.contains("hair")
                || name_lower.contains("发")
                || name_lower.contains("髪")
            {
                sprite.depth
            } else if HEAD_KEYWORDS.iter().any(|&kw| name_lower.contains(kw)) {
                face_depth
            } else {
                body_depth
            };

            let focus_depth = 0.55f64;
            let max_shift_x = 8.0f32;
            let max_shift_y = 5.0f32;
            let shift_x = (focus_depth - shift_depth) as f32 * max_shift_x * gaze_x;
            let shift_y = (focus_depth - shift_depth) as f32 * max_shift_y * gaze_y;

            let mut dx = sprite.x + shift_x;
            let mut dy = sprite.y + shift_y;
            let mut dw = sprite.width;
            let mut dh = sprite.height;

            let is_mouth = name_lower.contains("mouth") || name_lower.contains("嘴");
            let is_eyebrow = name_lower.contains("eyebrow") || name_lower.contains("眉");
            let is_eye = (name_lower.contains("eyelash")
                || name_lower.contains("irides")
                || name_lower.contains("eyewhite")
                || name_lower.contains("眼"))
                && !name_lower.contains("eyebrow");
            let is_hair = name_lower.contains("hair")
                || name_lower.contains("发")
                || name_lower.contains("髪");

            let is_head_layer = HEAD_KEYWORDS.iter().any(|&kw| name_lower.contains(kw)) || is_hair;
            if is_head_layer {
                dx += head_x;
                dy += breath_offset * 0.55 + head_y;
            } else {
                if BODY_KEYWORDS.iter().any(|&kw| name_lower.contains(kw)) {
                    let original_h = dh;
                    dh = dh * (1.0 + breath_expand * 0.006);
                    dy -= (dh - original_h) * 0.42;
                }
                dy += breath_offset * 0.22 + body_y;
            }

            if is_eyebrow {
                let mut eyebrow_offset = -mouth_visual * 0.35;
                if mood == "Happy" || mood == "Teasing" || mood == "Proud" {
                    eyebrow_offset = -1.2 - mouth_visual * 0.8;
                } else if mood == "Angry" {
                    eyebrow_offset = 1.0;
                } else if mood == "Sulking" || mood == "Sad" || mood == "Depressed" {
                    eyebrow_offset = 1.4;
                }
                dy += eyebrow_offset;
            }

            if is_eye {
                let mut mood_squint = 1.0f32;
                if mood == "Happy" || mood == "Teasing" || mood == "Proud" {
                    mood_squint = 0.94;
                } else if mood == "Sulking" || mood == "Sad" || mood == "Depressed" {
                    mood_squint = 0.90;
                }
                let eye_scale = if name_lower.contains("left") || name_lower.contains("左") {
                    blink_left_scale
                } else if name_lower.contains("right") || name_lower.contains("右") {
                    blink_right_scale
                } else {
                    blink_left_scale.min(blink_right_scale)
                };
                let center_y = dy + dh / 2.0;
                dh = dh * eye_scale * mood_squint;
                dy = center_y - dh / 2.0;
            }

            if is_mouth {
                let base_scale_w = 1.0 + 0.15 * mouth_visual;
                let base_scale_h = 1.0 + 0.45 * mouth_visual;
                let original_w = dw;
                let original_h = dh;
                dw = (dw * base_scale_w).max(4.0);
                dh = (dh * base_scale_h).max(1.2);
                dx -= (dw - original_w) / 2.0;
                dy -= (dh - original_h) / 2.0;
                // Record the transformed mouth rect for the procedural
                // cavity and crossfade the closed-mouth texture out as
                // the mouth opens (matches Web globalAlpha = 1-open/0.15).
                self.mouth_bounds = Some([dx, dy, dw, dh]);
            }

            let right = dx + dw;
            let bottom = dy + dh;
            // Crossfade: fade the closed-mouth texture out once the
            // procedural cavity fades in. Below open=0.15 the closed
            // texture is fully visible; at/above it is gone.
            let mut opacity = sprite.opacity;
            if is_mouth && mouth_visual > 0.05 {
                opacity *= (1.0 - mouth_visual / 0.15).max(0.0);
            }

            let mut vertices = [
                Vertex {
                    position: [dx, dy],
                    uv: [0.0, 0.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [right, dy],
                    uv: [1.0, 0.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [right, bottom],
                    uv: [1.0, 1.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [dx, dy],
                    uv: [0.0, 0.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [right, bottom],
                    uv: [1.0, 1.0],
                    opacity,
                    character_motion: 1.0,
                },
                Vertex {
                    position: [dx, bottom],
                    uv: [0.0, 1.0],
                    opacity,
                    character_motion: 1.0,
                },
            ];

            if is_hair {
                let head_sway = -gaze_x * 0.0018;
                let motion_sway = -head_x * 0.008;
                let shx = 0.03 * (time_s * 2.5).sin()
                    + 0.01 * (time_s * 6.0).sin()
                    + head_sway as f64
                    + motion_sway as f64;
                for v in &mut vertices {
                    v.position[0] = v.position[0] + shx as f32 * (v.position[1] - dy);
                }
            }

            self.queue
                .write_buffer(&sprite.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
        // Stash the latest mouth-open and mood so render() can rebuild
        // the procedural cavity without re-deriving them.
        self.mouth_open = mouth_visual;
        self.mood = mood.to_string();
    }

    /// Rebuild the mood overlay sprite if the mood changed since the last
    /// build, otherwise keep the cached sprite. Returns the overlay to draw
    /// (or None if the mood has no overlay). Caching avoids re-rasterizing the
    /// face-sized overlay every frame.
    fn rebuild_mood_overlay(&mut self) {
        let current = if self.mood.is_empty() {
            None
        } else {
            Some(self.mood.clone())
        };
        if self.mood_overlay_mood == current {
            return;
        }
        self.mood_overlay_mood = current.clone();
        let Some(face) = self.face_bounds else {
            self.mood_overlay = None;
            return;
        };
        let Some(mood) = current else {
            self.mood_overlay = None;
            return;
        };
        let bmp = crate::text::rasterize_mood_overlay(face, &mood);
        self.mood_overlay = bmp.map(|bmp| {
            let [fx, fy, fw, fh] = face;
            create_rgba_sprite(
                &self.device,
                &self.queue,
                &self.view_buffer,
                &self.bind_group_layout,
                &self.sampler,
                &bmp.rgba,
                bmp.width,
                bmp.height,
                [fx, fy, fx + fw, fy + fh],
                1.0,
                1.0,
                "elaina-native-mood-overlay",
            )
        });
    }

    /// Build this frame's procedural mouth cavity sprite, or None if the mouth
    /// is effectively closed (`mouth_open <= 0.05`) or no mouth rect is known.
    ///
    /// The cavity is rasterized face-relative when face bounds are available
    /// (matching the Web renderer's stable sizing) and placed at the transformed
    /// mouth rect. Opacity follows the Web fade-in curve
    /// `(open - 0.05) / 0.10` so the cavity appears as the closed texture fades.
    fn build_mouth_cavity(&self) -> Option<Sprite> {
        use crate::text::rasterize_procedural_mouth;
        if self.mouth_open <= 0.05 {
            return None;
        }
        let mouth = self.mouth_bounds?;
        let bmp = rasterize_procedural_mouth(mouth, self.face_bounds, self.mouth_open, &self.mood)?;
        // Place the cavity pixmap (which covers the mouth rect + padding) so its
        // top-left aligns with the mouth rect minus the pad the rasterizer used.
        let [mx, my, mw, mh] = mouth;
        let pad = (mw.max(mh) * 0.5).max(8.0);
        let x = mx - pad;
        let y = my - pad;
        let right = x + bmp.width as f32;
        let bottom = y + bmp.height as f32;
        // Crossfade the cavity in as the closed texture fades out (baked into
        // the sprite vertices via create_rgba_sprite's opacity param).
        let alpha = ((self.mouth_open - 0.05) / 0.10).clamp(0.0, 1.0);
        let sprite = create_rgba_sprite(
            &self.device,
            &self.queue,
            &self.view_buffer,
            &self.bind_group_layout,
            &self.sampler,
            &bmp.rgba,
            bmp.width,
            bmp.height,
            [x, y, right, bottom],
            alpha,
            1.0,
            "elaina-native-mouth-cavity",
        );
        Some(sprite)
    }

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        let output = self.surface.get_current_texture()?;
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        // Rebuild the procedural mouth cavity for this frame while the
        // mouth is open. Done before the render pass because building a
        // sprite requires borrowing the device, which cannot happen
        // while a render pass is active.
        self.mouth_cavity = self.build_mouth_cavity();
        // Rebuild the mood overlay only when the mood changed (cached).
        self.rebuild_mood_overlay();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("elaina-native-render-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("elaina-native-render-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            for sprite in &self.sprites {
                let pipeline = self
                    .pipelines
                    .get(&sprite.blend_mode)
                    .or_else(|| self.pipelines.get(&elaina_render_bundle::BlendMode::Normal))
                    .expect("normal pipeline always present");
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &sprite.bind_group, &[]);
                pass.set_vertex_buffer(0, sprite.vertex_buffer.slice(..));
                pass.draw(0..6, 0..1);
            }
            if let Some(sprite) = &self.mouth_cavity {
                pass.set_pipeline(
                    self.pipelines
                        .get(&elaina_render_bundle::BlendMode::Normal)
                        .expect("normal pipeline always present"),
                );
                pass.set_bind_group(0, &sprite.bind_group, &[]);
                pass.set_vertex_buffer(0, sprite.vertex_buffer.slice(..));
                pass.draw(0..6, 0..1);
            }
            if let Some(sprite) = &self.mood_overlay {
                pass.set_pipeline(
                    self.pipelines
                        .get(&elaina_render_bundle::BlendMode::Normal)
                        .expect("normal pipeline always present"),
                );
                pass.set_bind_group(0, &sprite.bind_group, &[]);
                pass.set_vertex_buffer(0, sprite.vertex_buffer.slice(..));
                pass.draw(0..6, 0..1);
            }
            if let Some(sprite) = &self.bubble {
                pass.set_pipeline(
                    self.pipelines
                        .get(&elaina_render_bundle::BlendMode::Normal)
                        .expect("normal pipeline always present"),
                );
                pass.set_bind_group(0, &sprite.bind_group, &[]);
                pass.set_vertex_buffer(0, sprite.vertex_buffer.slice(..));
                pass.draw(0..6, 0..1);
            }
        }
        self.queue.submit(Some(encoder.finish()));
        output.present();
        self.present_count = self.present_count.saturating_add(1);
        Ok(())
    }

    fn set_bubble(&mut self, bitmap: BubbleBitmap, canvas: [f32; 2]) {
        self.bubble_bitmap = Some(bitmap);
        self.rebuild_bubble(canvas);
    }

    fn rebuild_bubble(&mut self, canvas: [f32; 2]) {
        let Some(bitmap) = self.bubble_bitmap.as_ref() else {
            self.bubble = None;
            return;
        };
        let max_width =
            (self.presentation_layout.bubble.max_width as f32).min((canvas[0] - 32.0).max(64.0));
        let scale = (max_width / bitmap.width as f32).min(1.0);
        let width = bitmap.width as f32 * scale;
        let height = bitmap.height as f32 * scale;
        let x = ((canvas[0] - width - 16.0).max(16.0)
            + self.presentation_layout.bubble.offset_x as f32)
            .clamp(0.0, (canvas[0] - width).max(0.0));
        let y = (16.0 + self.presentation_layout.bubble.offset_y as f32)
            .clamp(0.0, (canvas[1] - height).max(0.0));
        self.bubble = Some(create_rgba_sprite(
            &self.device,
            &self.queue,
            &self.view_buffer,
            &self.bind_group_layout,
            &self.sampler,
            &bitmap.rgba,
            bitmap.width,
            bitmap.height,
            [x, y, x + width, y + height],
            1.0,
            0.0,
            "elaina-native-bubble",
        ));
    }

    fn clear_bubble(&mut self) {
        self.bubble = None;
        self.bubble_bitmap = None;
    }
}

fn character_motion(layout: &CharacterLayoutSnapshot) -> [f32; 4] {
    [
        layout.offset_x as f32,
        layout.offset_y as f32,
        layout.scale_permille.clamp(250, 3000) as f32 / 1000.0,
        0.0,
    ]
}

fn create_rgba_sprite(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    view_buffer: &wgpu::Buffer,
    bind_group_layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    rgba: &[u8],
    texture_width: u32,
    texture_height: u32,
    rect: [f32; 4],
    opacity: f32,
    character_motion: f32,
    label: &str,
) -> Sprite {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: texture_width,
            height: texture_height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * texture_width),
            rows_per_image: Some(texture_height),
        },
        wgpu::Extent3d {
            width: texture_width,
            height: texture_height,
            depth_or_array_layers: 1,
        },
    );
    let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: view_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    let [x, y, right, bottom] = rect;
    let vertices = [
        Vertex {
            position: [x, y],
            uv: [0.0, 0.0],
            opacity,
            character_motion,
        },
        Vertex {
            position: [right, y],
            uv: [1.0, 0.0],
            opacity,
            character_motion,
        },
        Vertex {
            position: [right, bottom],
            uv: [1.0, 1.0],
            opacity,
            character_motion,
        },
        Vertex {
            position: [x, y],
            uv: [0.0, 0.0],
            opacity,
            character_motion,
        },
        Vertex {
            position: [right, bottom],
            uv: [1.0, 1.0],
            opacity,
            character_motion,
        },
        Vertex {
            position: [x, bottom],
            uv: [0.0, 1.0],
            opacity,
            character_motion,
        },
    ];
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    Sprite {
        vertex_buffer,
        bind_group,
        id: label.to_string(),
        x,
        y,
        width: right - x,
        height: bottom - y,
        depth: 0.0,
        opacity,
        blend_mode: elaina_render_bundle::BlendMode::Normal,
    }
}

struct SpeechPresentation {
    turn_id: String,
    speech_id: String,
    queue: audio::PlaybackQueue,
    started_emitted: bool,
    played_ms: u32,
}

struct ActiveSegment {
    segment_id: u32,
    started_at: Instant,
    duration_ms: u32,
    last_progress_at: Instant,
}

struct NativeApp {
    cache_dir: PathBuf,
    runtime_root: PathBuf,
    font_path: PathBuf,
    bundle: CharacterRenderBundle,
    window: Option<Arc<Window>>,
    renderer: Option<GpuRenderer>,
    fatal_error: Option<NativeWindowError>,
    needs_redraw: bool,
    event_sink: Arc<dyn NativeWindowEventSink>,
    hit_tester: Option<HitTester>,
    drag_state: DragState,
    drag_policy: DragPolicy,
    cursor_canvas: Option<CanvasPoint>,
    drag_window_origin: Option<PhysicalPosition<i32>>,
    drag_pointer_origin: Option<PhysicalPosition<i32>>,
    drag_canvas_origin: Option<CanvasPoint>,
    pointer: GlobalPointer,
    window_mode: String,
    cursor_hittest: bool,
    hittest_fault_reported: bool,
    bubble_deadline: Option<Instant>,
    speech: Option<SpeechPresentation>,
    active_segment: Option<ActiveSegment>,
    audio_player: NativeAudioPlayer,
    parameters: animation::Parameters,
    procedural_motion: animation::ProceduralMotion,
    animation_started_at: Instant,
    last_animation_frame: Instant,
    visible: bool,
    outfit_id: String,
    mood: String,
    active_motion: String,
    motion_started_at: Option<Instant>,
    motion_duration: f64,
    mouth_visual: f32,
    presentation_layout: PresentationLayoutSnapshot,
    drag_interaction_counter: u64,
    active_drag_interaction: Option<String>,
    drag_preview_sequence: u64,
}

impl NativeApp {
    fn new(
        cache_dir: PathBuf,
        runtime_root: PathBuf,
        font_path: PathBuf,
        bundle: CharacterRenderBundle,
        event_sink: Arc<dyn NativeWindowEventSink>,
    ) -> Self {
        let session = DisplaySession::detect();
        Self {
            cache_dir,
            runtime_root,
            font_path,
            bundle,
            window: None,
            renderer: None,
            fatal_error: None,
            needs_redraw: true,
            event_sink,
            hit_tester: None,
            drag_state: DragState::default(),
            drag_policy: DragPolicy::default(),
            cursor_canvas: None,
            drag_window_origin: None,
            drag_pointer_origin: None,
            drag_canvas_origin: None,
            pointer: GlobalPointer::new(session),
            window_mode: match session {
                DisplaySession::Windows | DisplaySession::LinuxX11 => "overlay",
                DisplaySession::LinuxWayland => "safe_normal",
                DisplaySession::Unknown => "unknown",
            }
            .into(),
            cursor_hittest: true,
            hittest_fault_reported: false,
            bubble_deadline: None,
            speech: None,
            active_segment: None,
            audio_player: NativeAudioPlayer::new(),
            parameters: animation::Parameters::default(),
            procedural_motion: animation::ProceduralMotion::default(),
            animation_started_at: Instant::now(),
            last_animation_frame: Instant::now(),
            visible: true,
            outfit_id: String::new(),
            mood: String::new(),
            active_motion: "Idle".to_string(),
            motion_started_at: None,
            motion_duration: 0.95,
            mouth_visual: 0.0,
            presentation_layout: PresentationLayoutSnapshot::default(),
            drag_interaction_counter: 0,
            active_drag_interaction: None,
            drag_preview_sequence: 0,
        }
    }

    fn canvas_size(&self) -> [f32; 2] {
        [
            self.bundle.manifest.canvas_width as f32,
            self.bundle.manifest.canvas_height as f32,
        ]
    }

    fn emit_input(&self, event: InputEvent) {
        self.event_sink.input(&event);
    }

    fn update_click_through(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        if self.window_mode != "overlay" || !self.pointer.is_available() {
            self.set_cursor_hittest(&window, true);
            return;
        }
        if self.drag_state.is_active() {
            self.set_cursor_hittest(&window, true);
            return;
        }
        let interactive = self
            .pointer
            .position()
            .and_then(|global| global_to_canvas(&window, global, self.canvas_size()))
            .and_then(|point| {
                inverse_character_transform(
                    point,
                    &self.presentation_layout.character,
                    self.canvas_size(),
                )
            })
            .and_then(|point| {
                self.hit_tester
                    .as_ref()
                    .and_then(|tester| tester.hit_test(point))
            })
            .is_some();
        self.set_cursor_hittest(&window, interactive);
    }

    fn set_cursor_hittest(&mut self, window: &Window, enabled: bool) {
        if self.cursor_hittest == enabled {
            return;
        }
        match window.set_cursor_hittest(enabled) {
            Ok(()) => {
                self.cursor_hittest = enabled;
            }
            Err(error) if !self.hittest_fault_reported => {
                self.hittest_fault_reported = true;
                self.event_sink
                    .fault(&format!("native click-through unavailable: {error}"), true);
            }
            Err(_) => {}
        }
    }

    fn begin_platform_drag(&mut self, started: InputEvent) {
        self.emit_input(started);
    }

    fn drive_window_drag(&mut self, window: &Window) {
        if !self.drag_state.is_active() {
            return;
        }

        if self.pointer.left_button_pressed() == Some(false) {
            self.finish_window_drag(window);
            return;
        }

        let (Some(window_origin), Some(pointer_origin), Some(canvas_origin), Some(pointer)) = (
            self.drag_window_origin,
            self.drag_pointer_origin,
            self.drag_canvas_origin,
            self.pointer.position(),
        ) else {
            return;
        };
        let delta_x = pointer.x.saturating_sub(pointer_origin.x);
        let delta_y = pointer.y.saturating_sub(pointer_origin.y);
        let synthetic_point = CanvasPoint {
            x: canvas_origin.x + delta_x as f32,
            y: canvas_origin.y + delta_y as f32,
        };
        if let Some(event) = self.drag_state.on_move(synthetic_point, self.drag_policy) {
            if matches!(event, InputEvent::DragStarted { .. }) {
                self.drag_interaction_counter = self.drag_interaction_counter.saturating_add(1);
                self.active_drag_interaction =
                    Some(format!("native-drag-{}", self.drag_interaction_counter));
                self.drag_preview_sequence = 0;
                self.begin_platform_drag(event);
            } else {
                self.emit_input(event);
            }
        }
        if self.drag_state.is_dragging() {
            let next_position = PhysicalPosition::new(
                window_origin.x.saturating_add(delta_x),
                window_origin.y.saturating_add(delta_y),
            );
            window.set_outer_position(next_position);
            self.presentation_layout.window.anchor_x = next_position.x;
            self.presentation_layout.window.anchor_y = next_position.y;
            self.drag_preview_sequence = self.drag_preview_sequence.saturating_add(1);
            self.emit_presentation_layout(false);
        }
    }

    fn finish_window_drag(&mut self, window: &Window) {
        let was_dragging = self.drag_state.is_dragging();
        let final_point = match (
            self.drag_canvas_origin,
            self.drag_pointer_origin,
            self.pointer.position(),
        ) {
            (Some(origin), Some(pointer_origin), Some(pointer)) => CanvasPoint {
                x: origin.x + pointer.x.saturating_sub(pointer_origin.x) as f32,
                y: origin.y + pointer.y.saturating_sub(pointer_origin.y) as f32,
            },
            _ => self.cursor_canvas.unwrap_or(CanvasPoint { x: 0.0, y: 0.0 }),
        };
        if let Some(finished) = self.drag_state.on_release(final_point) {
            self.emit_input(finished);
        }
        if was_dragging {
            if let Ok(position) = window.outer_position() {
                self.presentation_layout.window.anchor_x = position.x;
                self.presentation_layout.window.anchor_y = position.y;
            }
            let size = window.inner_size();
            self.presentation_layout.window.width = size.width;
            self.presentation_layout.window.height = size.height;
            self.drag_preview_sequence = self.drag_preview_sequence.saturating_add(1);
            self.emit_presentation_layout(true);
        }
        self.drag_window_origin = None;
        self.drag_pointer_origin = None;
        self.drag_canvas_origin = None;
        self.active_drag_interaction = None;
    }

    fn emit_presentation_layout(&self, committed: bool) {
        let Some(interaction_id) = self.active_drag_interaction.clone() else {
            return;
        };
        self.event_sink
            .protocol_event(Event::PresentationLayoutChanged(
                PresentationLayoutChanged {
                    layout: self.presentation_layout.clone(),
                    base_revision: self.presentation_layout.revision,
                    source: "renderer.native".into(),
                    interaction_id,
                    preview_sequence: self.drag_preview_sequence,
                    committed,
                },
            ));
    }

    fn show_bubble(&mut self, window: &Window, bubble: Bubble) {
        match rasterize_bubble(&self.font_path, &bubble) {
            Ok(bitmap) => {
                let canvas = self.canvas_size();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.set_bubble(bitmap, canvas);
                    self.bubble_deadline = (bubble.duration_ms > 0)
                        .then(|| Instant::now() + Duration::from_millis(bubble.duration_ms as u64));
                    self.needs_redraw = true;
                    window.request_redraw();
                }
            }
            Err(error) => self.event_sink.fault(
                &format!("native bubble rasterization failed: {error}"),
                true,
            ),
        }
    }

    fn hide_bubble(&mut self, window: &Window) {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.clear_bubble();
        }
        self.bubble_deadline = None;
        self.needs_redraw = true;
        window.request_redraw();
    }

    fn reload_character(
        &mut self,
        window: Arc<Window>,
        bundle_root: PathBuf,
    ) -> Result<(), NativeWindowError> {
        let bundle = load_and_compile(&bundle_root, serde_json::Value::Null, "Elaina", "runtime")?;
        let (mut renderer, hit_tester) =
            block_on(GpuRenderer::new(window.clone(), &bundle_root, &bundle))?;
        renderer.capabilities.audio_playback = self.audio_player.support_state();
        renderer.capabilities.lip_sync = self.audio_player.support_state();
        self.cache_dir = bundle_root;
        self.bundle = bundle;
        self.hit_tester = Some(hit_tester);
        let canvas = [
            self.bundle.manifest.canvas_width as f32,
            self.bundle.manifest.canvas_height as f32,
        ];
        renderer.set_presentation_layout(self.presentation_layout.clone(), canvas);
        self.renderer = Some(renderer);
        self.event_sink.character_loaded(
            &self.cache_dir,
            self.bundle.nodes.len() as u32,
            self.bundle.texture_atlas_pages.len() as u32,
        );
        self.needs_redraw = true;
        window.request_redraw();
        Ok(())
    }

    fn drive_speech(&mut self, window: &Window) {
        if self.active_segment.is_some() {
            return;
        }
        let action = match self.speech.as_mut() {
            Some(speech) => speech.queue.next_action(),
            None => return,
        };
        match action {
            audio::PlaybackAction::Start { segment_ids } => {
                if let Some(segment_id) = segment_ids.first().copied() {
                    self.start_speech_segment(window, segment_id);
                }
            }
            audio::PlaybackAction::Advance { segment_id }
            | audio::PlaybackAction::Resume { segment_id } => {
                self.start_speech_segment(window, segment_id);
            }
            audio::PlaybackAction::SpeechFinished => {
                if let Some(speech) = self.speech.take() {
                    self.event_sink
                        .protocol_event(Event::SpeechFinished(SpeechLifecycle {
                            turn_id: speech.turn_id,
                            speech_id: speech.speech_id,
                        }));
                    self.hide_bubble(window);
                }
            }
            audio::PlaybackAction::Rebuffer { .. } | audio::PlaybackAction::Wait => {}
        }
    }

    fn start_speech_segment(&mut self, window: &Window, segment_id: u32) {
        let Some((segment, turn_id, speech_id, emit_started)) =
            self.speech.as_ref().and_then(|speech| {
                speech.queue.segment(segment_id).cloned().map(|segment| {
                    (
                        segment,
                        speech.turn_id.clone(),
                        speech.speech_id.clone(),
                        !speech.started_emitted,
                    )
                })
            })
        else {
            self.event_sink
                .fault("playback queue selected a missing speech segment", true);
            return;
        };

        match resolve_audio_resource(&self.runtime_root, &segment.audio_resource)
            .and_then(|path| self.audio_player.play(&path))
        {
            Ok(()) => {}
            Err(error) => self.event_sink.fault(
                &format!("native audio playback degraded to timing-only: {error}"),
                true,
            ),
        }
        let Some(speech) = self.speech.as_mut() else {
            return;
        };
        if !speech.queue.mark_active(segment_id) {
            self.event_sink
                .fault("playback queue rejected active segment transition", true);
            return;
        }
        if emit_started {
            speech.started_emitted = true;
            self.event_sink
                .protocol_event(Event::SpeechStarted(SpeechLifecycle {
                    turn_id: turn_id.clone(),
                    speech_id: speech_id.clone(),
                }));
        }
        self.event_sink
            .protocol_event(Event::SpeechSegmentStarted(SpeechSegment {
                turn_id,
                speech_id,
                segment_id,
            }));
        let now = Instant::now();
        self.active_segment = Some(ActiveSegment {
            segment_id,
            started_at: now,
            duration_ms: segment.duration_ms.max(1),
            last_progress_at: now,
        });
        self.parameters.set(animation::param::MOUTH_OPEN, 0.35);
        self.needs_redraw = true;
        window.request_redraw();
    }

    fn poll_speech(&mut self, window: &Window) {
        if self.active_segment.is_none() {
            self.drive_speech(window);
            return;
        }
        let now = Instant::now();
        let finished = self.active_segment.as_ref().is_some_and(|active| {
            now.duration_since(active.started_at)
                >= Duration::from_millis(active.duration_ms as u64)
        });
        if finished {
            let active = self.active_segment.take().expect("checked active segment");
            self.audio_player.stop();
            if let Some(speech) = self.speech.as_mut() {
                speech.queue.active_finished();
                speech.played_ms = speech.played_ms.saturating_add(active.duration_ms);
                self.event_sink
                    .protocol_event(Event::SpeechSegmentFinished(SpeechSegment {
                        turn_id: speech.turn_id.clone(),
                        speech_id: speech.speech_id.clone(),
                        segment_id: active.segment_id,
                    }));
            }
            self.parameters.set(animation::param::MOUTH_OPEN, 0.0);
            self.needs_redraw = true;
            window.request_redraw();
            self.drive_speech(window);
            return;
        }

        let should_emit = self.active_segment.as_ref().is_some_and(|active| {
            now.duration_since(active.last_progress_at) >= Duration::from_millis(100)
        });
        if should_emit {
            let (elapsed_ms, duration_ms) = {
                let active = self
                    .active_segment
                    .as_mut()
                    .expect("checked active segment");
                active.last_progress_at = now;
                (
                    now.duration_since(active.started_at).as_millis() as u32,
                    active.duration_ms,
                )
            };
            if let Some(speech) = self.speech.as_ref() {
                let played_ms = speech.played_ms.saturating_add(elapsed_ms.min(duration_ms));
                self.event_sink
                    .protocol_event(Event::SpeechProgress(SpeechProgress {
                        turn_id: speech.turn_id.clone(),
                        speech_id: speech.speech_id.clone(),
                        played_ms,
                        total_ms: speech.queue.total_duration_ms().max(played_ms),
                    }));
            }
            let mouth = if (elapsed_ms / 120) % 2 == 0 {
                0.72
            } else {
                0.28
            };
            self.parameters.set(animation::param::MOUTH_OPEN, mouth);
            self.needs_redraw = true;
            window.request_redraw();
        }
    }

    fn next_speech_deadline(&self) -> Option<Instant> {
        self.active_segment.as_ref().map(|active| {
            let finish = active.started_at + Duration::from_millis(active.duration_ms as u64);
            let progress = active.last_progress_at + Duration::from_millis(100);
            finish.min(progress)
        })
    }

    fn tick_animation(&mut self, window: &Window) {
        if !self.visible {
            return;
        }
        let now = Instant::now();
        if now.duration_since(self.last_animation_frame) < INPUT_POLL_INTERVAL {
            return;
        }
        let time_s = now.duration_since(self.animation_started_at).as_secs_f64();
        self.procedural_motion.advance(&mut self.parameters, time_s);
        self.parameters
            .approach(animation::param::BODY_OFFSET, 0.0, 0.08);

        let target_mouth = self.parameters.get(animation::param::MOUTH_OPEN) as f32;
        let rate = if target_mouth > self.mouth_visual {
            0.50
        } else {
            0.24
        };
        self.mouth_visual = self.mouth_visual + (target_mouth - self.mouth_visual) * rate;

        let elapsed = self
            .motion_started_at
            .map(|start| now.duration_since(start).as_secs_f64())
            .unwrap_or(999.0);

        let canvas = self.canvas_size();
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.update_motion(
                canvas,
                &self.parameters,
                time_s,
                &self.mood,
                &self.active_motion,
                elapsed,
                self.motion_duration,
                self.mouth_visual,
            );
            self.needs_redraw = true;
            window.request_redraw();
        }
        self.last_animation_frame = now;
    }

    fn next_animation_deadline(&self) -> Option<Instant> {
        self.visible
            .then(|| self.last_animation_frame + INPUT_POLL_INTERVAL)
    }
}

impl ApplicationHandler<NativeWindowCommand> for NativeApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = WindowAttributes::default()
            .with_title("Elaina Native Renderer")
            .with_inner_size(LogicalSize::new(720.0, 720.0))
            .with_transparent(true)
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(true)
            .with_window_level(WindowLevel::AlwaysOnTop);
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fatal_error = Some(NativeWindowError::EventLoop(error.to_string()));
                event_loop.exit();
                return;
            }
        };
        match block_on(GpuRenderer::new(
            window.clone(),
            &self.cache_dir,
            &self.bundle,
        )) {
            Ok((mut renderer, hit_tester)) => {
                renderer.capabilities.audio_playback = self.audio_player.support_state();
                renderer.capabilities.lip_sync = self.audio_player.support_state();
                self.event_sink.ready(&renderer.capabilities);
                self.event_sink.character_loaded(
                    &self.cache_dir,
                    self.bundle.nodes.len() as u32,
                    self.bundle.texture_atlas_pages.len() as u32,
                );
                self.hit_tester = Some(hit_tester);
                self.renderer = Some(renderer);
                self.needs_redraw = true;
                window.request_redraw();
                self.window = Some(window);
            }
            Err(error) => {
                self.event_sink.fault(&error.to_string(), false);
                self.fatal_error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: NativeWindowCommand) {
        let Some(window) = self.window.clone() else {
            return;
        };
        match event {
            NativeWindowCommand::ApplySceneSnapshot {
                envelope_sequence,
                snapshot,
            } => {
                let window_layout = snapshot
                    .presentation_layout
                    .as_ref()
                    .map(|layout| layout.window.clone())
                    .unwrap_or_else(|| snapshot.window.clone());
                self.presentation_layout =
                    snapshot
                        .presentation_layout
                        .unwrap_or_else(|| PresentationLayoutSnapshot {
                            window: window_layout.clone(),
                            ..PresentationLayoutSnapshot::default()
                        });
                if Path::new(&snapshot.character.bundle_root) != self.cache_dir {
                    if let Err(error) = self.reload_character(
                        window.clone(),
                        PathBuf::from(&snapshot.character.bundle_root),
                    ) {
                        self.event_sink
                            .fault(&format!("snapshot character reload failed: {error}"), true);
                    }
                }
                self.outfit_id = snapshot.character.outfit_id;
                self.mood = snapshot.character.mood;
                self.speech = snapshot.speech.map(|speech| {
                    let mut queue = audio::PlaybackQueue::new(2, 1);
                    if speech.finalized {
                        queue.finalize();
                    }
                    SpeechPresentation {
                        turn_id: speech.turn_id,
                        speech_id: speech.speech_id,
                        queue,
                        started_emitted: false,
                        played_ms: 0,
                    }
                });
                apply_layout(&window, &window_layout);
                let canvas = self.canvas_size();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.set_presentation_layout(self.presentation_layout.clone(), canvas);
                }
                self.window_mode = window_layout.mode;
                self.visible = snapshot.character.visible && self.window_mode != "hidden";
                window.set_visible(self.visible);
                self.needs_redraw = self.visible;
                if self.needs_redraw {
                    window.request_redraw();
                }
                self.event_sink.scene_applied(envelope_sequence);
            }
            NativeWindowCommand::LoadCharacter(command) => {
                if let Err(error) =
                    self.reload_character(window.clone(), PathBuf::from(command.bundle_root))
                {
                    self.event_sink
                        .fault(&format!("character reload failed: {error}"), true);
                }
            }
            NativeWindowCommand::SetOutfit(command) => {
                self.outfit_id = command.outfit_id;
            }
            NativeWindowCommand::SetMood(command) => {
                self.mood = command.mood.clone();
                self.parameters.set(
                    &format!("emotion:{}", command.mood),
                    command.weight_permille.min(1000) as f64 / 1000.0,
                );
                self.needs_redraw = true;
                window.request_redraw();
            }
            NativeWindowCommand::SetVisibility(visible) => {
                self.visible = visible;
                window.set_visible(visible);
                self.needs_redraw = visible;
                if visible {
                    window.request_redraw();
                }
            }
            NativeWindowCommand::SetLayout(layout) => {
                window.set_outer_position(PhysicalPosition::new(layout.anchor_x, layout.anchor_y));
                let _ = window.request_inner_size(PhysicalSize::new(layout.width, layout.height));
            }
            NativeWindowCommand::SetPresentationLayout(layout) => {
                apply_layout(&window, &layout.window);
                self.presentation_layout = layout.clone();
                let canvas = self.canvas_size();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.set_presentation_layout(layout, canvas);
                }
            }
            NativeWindowCommand::SetGazeTarget(command) => {
                self.parameters.set(
                    animation::param::GAZE_X,
                    command.x_permille.clamp(-1000, 1000) as f64 / 1000.0,
                );
                self.parameters.set(
                    animation::param::GAZE_Y,
                    command.y_permille.clamp(-1000, 1000) as f64 / 1000.0,
                );
                self.needs_redraw = true;
                window.request_redraw();
            }
            NativeWindowCommand::PlayMotion(command) => {
                self.parameters.set(
                    &format!("motion:{}:{}", command.motion_group, command.motion_name),
                    1.0,
                );
                self.parameters.set(animation::param::BODY_OFFSET, 0.65);
                self.active_motion = command.motion_group.clone();
                self.motion_started_at = Some(Instant::now());
                if command.motion_group == "Tap" {
                    self.motion_duration = 0.72;
                } else if command.motion_group.starts_with("action_") {
                    self.motion_duration = 1.2;
                } else {
                    self.motion_duration = 0.95;
                }
                self.needs_redraw = true;
                window.request_redraw();
            }
            NativeWindowCommand::BeginSpeech(command) => {
                self.speech = Some(SpeechPresentation {
                    turn_id: command.control.turn_id.clone(),
                    speech_id: command.control.speech_id.clone(),
                    queue: audio::PlaybackQueue::new(2, 1),
                    started_emitted: false,
                    played_ms: 0,
                });
                self.show_bubble(
                    &window,
                    Bubble {
                        kind: BubbleKind::Speech,
                        text: command.display_text,
                        duration_ms: 0,
                        secondary: None,
                    },
                );
            }
            NativeWindowCommand::AppendSpeechSegment(command) => {
                let Some(speech) = self.speech.as_mut() else {
                    self.event_sink
                        .fault("speech segment arrived before begin_speech", true);
                    return;
                };
                if speech.turn_id != command.control.turn_id
                    || speech.speech_id != command.control.speech_id
                {
                    self.event_sink.fault(
                        "speech segment correlation does not match active speech",
                        true,
                    );
                    return;
                }
                if !speech.queue.enqueue(audio::PlaybackSegment {
                    segment_id: command.control.segment_id,
                    audio_resource: command.audio_resource,
                    duration_ms: command.control.timing.duration_ms,
                    crossfade_ms: command.control.timing.crossfade_ms,
                }) {
                    self.event_sink
                        .fault("duplicate speech segment was ignored", true);
                }
                self.drive_speech(&window);
            }
            NativeWindowCommand::CommitSpeech(command) => {
                if let Some(speech) = self.speech.as_mut() {
                    if speech.turn_id == command.turn_id && speech.speech_id == command.speech_id {
                        speech.queue.finalize();
                    } else {
                        self.event_sink
                            .fault("commit_speech does not match active speech", true);
                    }
                }
                self.drive_speech(&window);
            }
            NativeWindowCommand::StopSpeech(command) => {
                let matches = self.speech.as_ref().is_some_and(|speech| {
                    speech.turn_id == command.turn_id && speech.speech_id == command.speech_id
                });
                if matches {
                    self.audio_player.stop();
                    self.active_segment = None;
                    self.speech = None;
                    self.parameters.set(animation::param::MOUTH_OPEN, 0.0);
                    self.hide_bubble(&window);
                    self.event_sink
                        .protocol_event(Event::SpeechStopped(SpeechLifecycle {
                            turn_id: command.turn_id,
                            speech_id: command.speech_id,
                        }));
                }
            }
            NativeWindowCommand::ShowBubble(command) => {
                self.show_bubble(
                    &window,
                    Bubble {
                        kind: BubbleKind::Speech,
                        text: command.text,
                        duration_ms: command.duration_ms,
                        secondary: None,
                    },
                );
            }
            NativeWindowCommand::HideBubble => self.hide_bubble(&window),
            NativeWindowCommand::SetPlatformMode(mode) => {
                let visible = mode != "hidden";
                self.window_mode = mode;
                self.visible = visible;
                window.set_visible(visible);
                self.needs_redraw = visible;
                if visible {
                    window.request_redraw();
                }
            }
            NativeWindowCommand::RequestMetrics(_) => {
                let present_count = self
                    .renderer
                    .as_ref()
                    .map(|renderer| renderer.present_count)
                    .unwrap_or(0);
                self.event_sink.protocol_event(Event::Metrics(Metrics {
                    frame_p50_ms: 0.0,
                    frame_p95_ms: 0.0,
                    present_count,
                    idle_visible_cpu_permille: 0,
                }));
            }
            NativeWindowCommand::Shutdown(reason) => {
                self.event_sink.shutdown(&reason);
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };
        if window.id() != window_id {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.event_sink.shutdown("window_close_requested");
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                let canvas = self.canvas_size();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height, canvas);
                    self.needs_redraw = true;
                    window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_canvas =
                    surface_to_canvas(position, window.inner_size(), self.canvas_size()).and_then(
                        |point| {
                            inverse_character_transform(
                                point,
                                &self.presentation_layout.character,
                                self.canvas_size(),
                            )
                        },
                    );
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let Some(point) = self.cursor_canvas else {
                    return;
                };
                match state {
                    ElementState::Pressed => {
                        if let Some(tester) = self.hit_tester.as_ref() {
                            let _ = self.drag_state.on_press(point, tester, self.drag_policy);
                            if self.drag_state.is_active() {
                                self.drag_window_origin = window.outer_position().ok();
                                self.drag_pointer_origin = self.pointer.position();
                                self.drag_canvas_origin = Some(point);
                            }
                        }
                    }
                    ElementState::Released => {
                        self.finish_window_drag(&window);
                    }
                }
            }
            WindowEvent::Focused(false) => {
                if self.pointer.left_button_pressed() == Some(false) {
                    self.finish_window_drag(&window);
                }
            }
            WindowEvent::RedrawRequested => {
                if !self.needs_redraw {
                    return;
                }
                self.needs_redraw = false;
                let canvas = self.canvas_size();
                if let Some(renderer) = self.renderer.as_mut() {
                    match renderer.render() {
                        Ok(()) => {}
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            let size = window.inner_size();
                            renderer.resize(size.width, size.height, canvas);
                            self.needs_redraw = true;
                            window.request_redraw();
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(wgpu::SurfaceError::Timeout | wgpu::SurfaceError::Other) => {
                            self.needs_redraw = true;
                            window.request_redraw();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if self.bubble_deadline.is_some_and(|deadline| deadline <= now) {
            if let Some(window) = self.window.clone() {
                self.hide_bubble(&window);
            }
        }
        if let Some(window) = self.window.clone() {
            self.drive_window_drag(&window);
            self.poll_speech(&window);
            self.tick_animation(&window);
        }
        self.update_click_through();
        let pointer_deadline = (self.window_mode == "overlay" && self.pointer.is_available())
            .then(|| now + INPUT_POLL_INTERVAL);
        let next_deadline = [
            pointer_deadline,
            self.bubble_deadline,
            self.next_speech_deadline(),
            self.next_animation_deadline(),
        ]
        .into_iter()
        .flatten()
        .min();
        match next_deadline {
            Some(deadline) => event_loop.set_control_flow(ControlFlow::WaitUntil(deadline)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

/// Run the native renderer window for an approved cache-v3 directory.
pub fn run(cache_dir: &Path) -> Result<(), NativeWindowError> {
    run_internal(
        cache_dir,
        default_font_path(),
        None,
        Arc::new(NullEventSink),
    )
}

/// Run the native window as a supervised renderer host.
pub fn run_supervised(
    cache_dir: &Path,
    font_path: PathBuf,
    command_rx: mpsc::Receiver<NativeWindowCommand>,
    event_sink: Arc<dyn NativeWindowEventSink>,
) -> Result<(), NativeWindowError> {
    run_internal(cache_dir, font_path, Some(command_rx), event_sink)
}

fn run_internal(
    cache_dir: &Path,
    font_path: PathBuf,
    command_rx: Option<mpsc::Receiver<NativeWindowCommand>>,
    event_sink: Arc<dyn NativeWindowEventSink>,
) -> Result<(), NativeWindowError> {
    let bundle = load_and_compile(cache_dir, serde_json::Value::Null, "Elaina", "runtime")?;
    let runtime_root = font_path
        .ancestors()
        .nth(3)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let event_loop = EventLoop::<NativeWindowCommand>::with_user_event()
        .build()
        .map_err(|error| NativeWindowError::EventLoop(error.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    if let Some(command_rx) = command_rx {
        let proxy = event_loop.create_proxy();
        std::thread::spawn(move || {
            while let Ok(command) = command_rx.recv() {
                if proxy.send_event(command).is_err() {
                    break;
                }
            }
        });
    }
    let mut app = NativeApp::new(
        cache_dir.to_path_buf(),
        runtime_root,
        font_path,
        bundle,
        event_sink,
    );
    event_loop
        .run_app(&mut app)
        .map_err(|error| NativeWindowError::EventLoop(error.to_string()))?;
    match app.fatal_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn default_font_path() -> PathBuf {
    std::env::current_dir()
        .unwrap_or_default()
        .join("Data")
        .join("Fonts")
        .join("LXGWWenKai-Regular.ttf")
}

fn apply_layout(window: &Window, layout: &elaina_render_protocol::snapshot::WindowSnapshot) {
    window.set_outer_position(PhysicalPosition::new(layout.anchor_x, layout.anchor_y));
    if layout.width > 0 && layout.height > 0 {
        let _ = window.request_inner_size(PhysicalSize::new(layout.width, layout.height));
    }
    window.set_visible(layout.mode != "hidden");
}

fn global_to_canvas(
    window: &Window,
    global: PhysicalPosition<i32>,
    canvas: [f32; 2],
) -> Option<CanvasPoint> {
    let origin = window.outer_position().ok()?;
    let local = PhysicalPosition::new((global.x - origin.x) as f64, (global.y - origin.y) as f64);
    surface_to_canvas(local, window.inner_size(), canvas)
}

fn surface_to_canvas(
    position: PhysicalPosition<f64>,
    surface: PhysicalSize<u32>,
    canvas: [f32; 2],
) -> Option<CanvasPoint> {
    if surface.width == 0 || surface.height == 0 || canvas[0] <= 0.0 || canvas[1] <= 0.0 {
        return None;
    }
    let surface_width = surface.width as f32;
    let surface_height = surface.height as f32;
    let scale = (surface_width / canvas[0]).min(surface_height / canvas[1]) * 0.96;
    if scale <= 0.0 {
        return None;
    }
    let offset_x = (surface_width - canvas[0] * scale) * 0.5;
    let offset_y = (surface_height - canvas[1] * scale) * 0.5;
    let x = (position.x as f32 - offset_x) / scale;
    let y = (position.y as f32 - offset_y) / scale;
    (x >= 0.0 && x < canvas[0] && y >= 0.0 && y < canvas[1]).then_some(CanvasPoint { x, y })
}

fn inverse_character_transform(
    point: CanvasPoint,
    layout: &CharacterLayoutSnapshot,
    canvas: [f32; 2],
) -> Option<CanvasPoint> {
    if canvas[0] <= 0.0 || canvas[1] <= 0.0 {
        return None;
    }
    let scale = layout.scale_permille.clamp(250, 3000) as f32 / 1000.0;
    let center_x = canvas[0] * 0.5;
    let center_y = canvas[1] * 0.5;
    let x = center_x + (point.x - center_x - layout.offset_x as f32) / scale;
    let y = center_y + (point.y - center_y - layout.offset_y as f32) / scale;
    (x >= 0.0 && x < canvas[0] && y >= 0.0 && y < canvas[1]).then_some(CanvasPoint { x, y })
}

fn resolve_texture_path(cache_dir: &Path, reference: &str) -> PathBuf {
    let direct = cache_dir.join(reference);
    if direct.exists() {
        return direct;
    }
    Path::new(reference)
        .file_name()
        .map(|name| cache_dir.join(name))
        .unwrap_or(direct)
}

fn preferred_backends() -> wgpu::Backends {
    #[cfg(target_os = "windows")]
    {
        // wgpu's DX12 HWND surface exposes only CompositeAlphaMode::Opaque.
        // A transparent top-level overlay therefore requires Vulkan WSI on
        // Windows; failing to initialize is safer than presenting a black
        // opaque rectangle over the desktop.
        return wgpu::Backends::VULKAN;
    }
    #[cfg(target_os = "linux")]
    {
        return wgpu::Backends::VULKAN | wgpu::Backends::GL;
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        wgpu::Backends::PRIMARY
    }
}

fn select_transparent_alpha_mode(
    modes: &[wgpu::CompositeAlphaMode],
) -> Option<wgpu::CompositeAlphaMode> {
    modes
        .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        .then_some(wgpu::CompositeAlphaMode::PreMultiplied)
}

fn map_backend(backend: wgpu::Backend) -> GpuBackend {
    match backend {
        wgpu::Backend::Dx12 => GpuBackend::D3d12,
        wgpu::Backend::Vulkan => GpuBackend::Vulkan,
        wgpu::Backend::Metal => GpuBackend::Metal,
        wgpu::Backend::Gl => GpuBackend::Gl,
        _ => GpuBackend::Unknown,
    }
}

/// Build a sprite render pipeline with a specific fixed-function blend state.
///
/// All per-blend-mode pipelines share the same vertex layout, shader, and
/// primitive state; only the fragment `BlendState` differs, so a single helper
/// avoids duplicating the ~30-line `RenderPipelineDescriptor` per mode.
fn make_sprite_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    label: &str,
    blend: wgpu::BlendState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x2,
                    1 => Float32x2,
                    2 => Float32,
                    3 => Float32
                ],
            }],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}

/// Map a PSD blend mode to a wgpu `BlendState` assuming **premultiplied** source
/// (sprite textures are premultiplied on load, and the fragment shader only
/// scales by opacity). The alpha component is always standard premultiplied
/// `One / OneMinusSrcAlpha` so layer compositing stays correct regardless of
/// the RGB blend.
///
/// PSD blend modes require an isolated model-composition backdrop before the
/// final transparent-window composite. Until that offscreen pass lands, every
/// non-Normal mode degrades to Normal: applying Multiply directly against the
/// transparent desktop surface produced large black regions in the production
/// back-hair layer.
fn blend_state_for(mode: elaina_render_bundle::BlendMode) -> wgpu::BlendState {
    use elaina_render_bundle::BlendMode;
    let (src, dst, op) = match mode {
        // out = S*Sa + D*(1-Sa)  (standard premultiplied source-over)
        BlendMode::Normal => (
            wgpu::BlendFactor::One,
            wgpu::BlendFactor::OneMinusSrcAlpha,
            wgpu::BlendOperation::Add,
        ),
        // Direct surface blending has the desktop/transparent swapchain as the
        // backdrop rather than the already-composited character. Degrade until
        // the renderer owns an offscreen model-composition pass.
        BlendMode::Multiply
        | BlendMode::Screen
        | BlendMode::Darken
        | BlendMode::Lighten
        | BlendMode::Overlay
        | BlendMode::ColorDodge
        | BlendMode::ColorBurn
        | BlendMode::HardLight
        | BlendMode::SoftLight
        | BlendMode::Difference
        | BlendMode::Exclusion
        | BlendMode::Hue
        | BlendMode::Saturation
        | BlendMode::Color
        | BlendMode::Luminosity => (
            wgpu::BlendFactor::One,
            wgpu::BlendFactor::OneMinusSrcAlpha,
            wgpu::BlendOperation::Add,
        ),
    };
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: src,
            dst_factor: dst,
            operation: op,
        },
        // Alpha channel always composites with standard premultiplied rules so
        // layered transparency stays correct regardless of the RGB blend mode.
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{
        blend_state_for, inverse_character_transform, preferred_backends,
        premultiply_rgba_in_place, select_transparent_alpha_mode,
    };
    use crate::input::CanvasPoint;
    use elaina_render_protocol::snapshot::CharacterLayoutSnapshot;

    #[test]
    fn premultiply_opaque_pixel_is_unchanged() {
        let mut px = [200u8, 100, 50, 255];
        premultiply_rgba_in_place(&mut px);
        assert_eq!(px, [200, 100, 50, 255]);
    }

    #[test]
    fn premultiply_transparent_pixel_rgb_is_zeroed() {
        // Transparent edge texels carry arbitrary RGB in PNGs; premultiply
        // must clear them so linear filtering does not bleed dark RGB.
        let mut px = [200u8, 100, 50, 0];
        premultiply_rgba_in_place(&mut px);
        assert_eq!(px, [0, 0, 0, 0]);
    }

    #[test]
    fn premultiply_half_alpha_scales_rgb() {
        let mut px = [200u8, 100, 50, 128];
        premultiply_rgba_in_place(&mut px);
        // (200*128+127)/255 ≈ 100; (100*128+127)/255 ≈ 50; (50*128+127)/255 ≈ 25
        assert_eq!(px, [100, 50, 25, 128]);
    }

    #[test]
    fn premultiply_preserves_alpha_channel() {
        let mut buf = [10u8, 20, 30, 64, 40, 50, 60, 200];
        premultiply_rgba_in_place(&mut buf);
        assert_eq!(buf[3], 64);
        assert_eq!(buf[7], 200);
    }

    #[test]
    fn transparent_surface_requires_premultiplied_alpha_mode() {
        assert_eq!(
            select_transparent_alpha_mode(&[
                wgpu::CompositeAlphaMode::Opaque,
                wgpu::CompositeAlphaMode::Inherit,
                wgpu::CompositeAlphaMode::PostMultiplied,
            ]),
            None
        );
        assert_eq!(
            select_transparent_alpha_mode(&[
                wgpu::CompositeAlphaMode::Opaque,
                wgpu::CompositeAlphaMode::PreMultiplied,
            ]),
            Some(wgpu::CompositeAlphaMode::PreMultiplied)
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_transparent_overlay_uses_vulkan() {
        assert_eq!(preferred_backends(), wgpu::Backends::VULKAN);
    }

    #[test]
    fn non_normal_blend_degrades_until_offscreen_composition_exists() {
        assert_eq!(
            blend_state_for(elaina_render_bundle::BlendMode::Multiply),
            blend_state_for(elaina_render_bundle::BlendMode::Normal)
        );
    }

    #[test]
    fn character_hit_testing_inverts_layout_transform() {
        let layout = CharacterLayoutSnapshot {
            offset_x: 40,
            offset_y: -20,
            scale_permille: 1500,
        };
        let base = CanvasPoint { x: 200.0, y: 300.0 };
        let canvas = [720.0, 720.0];
        let transformed = CanvasPoint {
            x: 360.0 + (base.x - 360.0) * 1.5 + 40.0,
            y: 360.0 + (base.y - 360.0) * 1.5 - 20.0,
        };

        let inverted =
            inverse_character_transform(transformed, &layout, canvas).expect("in canvas");
        assert!((inverted.x - base.x).abs() < 0.001);
        assert!((inverted.y - base.y).abs() < 0.001);
    }
}
