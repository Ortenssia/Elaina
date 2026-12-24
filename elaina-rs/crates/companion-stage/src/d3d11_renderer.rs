use crate::d2d_hud::D2DHudRenderer;
use crate::hud::{HudLayout, HudState};
use crate::layout::{BlendMode, LoadedOutfit, MipLevel, PreparedLayer};
use crate::motion::{Mat2D, MotionFrame};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::path::Path;
use windows::core::{s, Interface};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0,
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11InputLayout, ID3D11PixelShader, ID3D11RasterizerState, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_INDEX_BUFFER, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BIND_VERTEX_BUFFER, D3D11_BLEND_DESC, D3D11_BLEND_DEST_COLOR, D3D11_BLEND_INV_SRC_ALPHA,
    D3D11_BLEND_INV_SRC_COLOR, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BUFFER_DESC,
    D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_WRITE,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CULL_NONE, D3D11_FILL_SOLID, D3D11_FILTER_ANISOTROPIC,
    D3D11_INPUT_ELEMENT_DESC, D3D11_INPUT_PER_VERTEX_DATA, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_WRITE_DISCARD, D3D11_RASTERIZER_DESC, D3D11_RENDER_TARGET_BLEND_DESC,
    D3D11_SAMPLER_DESC, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_USAGE_IMMUTABLE,
    D3D11_VIEWPORT,
};
use windows::Win32::Graphics::DirectComposition::IDCompositionVisual;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16_UINT,
    DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory2, IDXGIFactory6,
    IDXGISwapChain1, DXGI_GPU_PREFERENCE_MINIMUM_POWER, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Vertex {
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct LayerUniforms {
    mat_row0: [f32; 4],
    mat_row1: [f32; 4],
    rect: [f32; 4],
    params: [f32; 4], // [alpha, soft_bend, wind_phase, pin_top_v]
    deform: [f32; 4], // [flutter_gain, 0, 0, 0]
}

struct D3D11Mesh {
    vb: ID3D11Buffer,
    ib: ID3D11Buffer,
    index_count: u32,
}

struct D3D11Sprite {
    srv: ID3D11ShaderResourceView,
    _tex: ID3D11Texture2D,
}

struct D3D11Layer {
    prepared_index: usize,
    blend_mode: BlendMode,
    use_soft_mesh: bool,
    srv: ID3D11ShaderResourceView,
    _tex: ID3D11Texture2D,
}

pub struct D3D11StageRenderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    width: u32,
    height: u32,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    rasterizer: ID3D11RasterizerState,
    sampler: ID3D11SamplerState,
    blend_normal: ID3D11BlendState,
    blend_multiply: ID3D11BlendState,
    blend_screen: ID3D11BlendState,
    cbuffer: ID3D11Buffer,
    quad_mesh: D3D11Mesh,
    soft_mesh: D3D11Mesh,
    layers: Vec<D3D11Layer>,
    mouth_sprites: HashMap<String, D3D11Sprite>,
    eye_sprites: Vec<(String, bool, D3D11Sprite)>,
    bone_scratch: Vec<Mat2D>,
    adapter_name: String,
    d2d_hud: Option<D2DHudRenderer>,
}

impl D3D11StageRenderer {
    pub fn new(
        visual: &IDCompositionVisual,
        width: u32,
        height: u32,
        outfit: &LoadedOutfit,
        project_root: Option<&Path>,
        dpi_scale: f32,
        enable_d2d_hud: bool,
    ) -> Result<Self, String> {
        let width = width.max(1);
        let height = height.max(1);

        // Prefer low-power integrated GPU on hybrid laptops so desktop accompaniment
        // does not wake up a discrete GPU on battery.
        let low_power_adapter: Option<IDXGIAdapter> = unsafe {
            CreateDXGIFactory1::<IDXGIFactory6>()
                .ok()
                .and_then(|f6| {
                    f6.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                        0,
                        DXGI_GPU_PREFERENCE_MINIMUM_POWER,
                    )
                    .ok()
                })
                .and_then(|a1| a1.cast::<IDXGIAdapter>().ok())
        };

        let (device, context) = unsafe {
            let mut dev = None;
            let mut ctx = None;
            let levels = [D3D_FEATURE_LEVEL_11_0];
            let hr = if let Some(ref preferred) = low_power_adapter {
                D3D11CreateDevice(
                    preferred,
                    D3D_DRIVER_TYPE_UNKNOWN,
                    windows::Win32::Foundation::HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut dev),
                    None,
                    Some(&mut ctx),
                )
            } else {
                Err(windows::core::Error::empty())
            };
            if hr.is_err() {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    windows::Win32::Foundation::HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut dev),
                    None,
                    Some(&mut ctx),
                )
                .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;
            }
            (
                dev.ok_or("D3D11 device missing")?,
                ctx.ok_or("D3D11 context missing")?,
            )
        };

        let dxgi_device: IDXGIDevice = device
            .cast()
            .map_err(|e| format!("cast IDXGIDevice failed: {e}"))?;
        let adapter: IDXGIAdapter = unsafe {
            dxgi_device
                .GetAdapter()
                .map_err(|e| format!("GetAdapter failed: {e}"))?
        };
        let adapter_name = unsafe {
            adapter
                .GetDesc()
                .map(|d| {
                    let end = d
                        .Description
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(d.Description.len());
                    String::from_utf16_lossy(&d.Description[..end])
                })
                .unwrap_or_else(|_| "Direct3D 11 GPU".into())
        };
        let factory: IDXGIFactory2 = unsafe {
            adapter
                .GetParent()
                .map_err(|e| format!("GetParent IDXGIFactory2 failed: {e}"))?
        };

        let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain: IDXGISwapChain1 = unsafe {
            factory
                .CreateSwapChainForComposition(&device, &sc_desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition failed: {e}"))?
        };
        unsafe {
            visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("IDCompositionVisual::SetContent failed: {e}"))?;
        }

        let rtv = create_rtv(&device, &swap_chain)?;

        let hlsl = include_str!("shader.hlsl");
        let vs_blob = compile_hlsl(hlsl, "vs_main", "vs_5_0")?;
        let ps_blob = compile_hlsl(hlsl, "ps_main", "ps_5_0")?;
        let vs_bytes = blob_bytes(&vs_blob);
        let ps_bytes = blob_bytes(&ps_blob);

        let vs = unsafe {
            let mut out = None;
            device
                .CreateVertexShader(vs_bytes, None, Some(&mut out))
                .map_err(|e| format!("CreateVertexShader failed: {e}"))?;
            out.ok_or("missing vertex shader")?
        };
        let ps = unsafe {
            let mut out = None;
            device
                .CreatePixelShader(ps_bytes, None, Some(&mut out))
                .map_err(|e| format!("CreatePixelShader failed: {e}"))?;
            out.ok_or("missing pixel shader")?
        };

        let input_desc = [D3D11_INPUT_ELEMENT_DESC {
            SemanticName: s!("TEXCOORD"),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 0,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        }];
        let input_layout = unsafe {
            let mut out = None;
            device
                .CreateInputLayout(&input_desc, vs_bytes, Some(&mut out))
                .map_err(|e| format!("CreateInputLayout failed: {e}"))?;
            out.ok_or("missing input layout")?
        };

        let rasterizer = unsafe {
            let desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut out = None;
            device
                .CreateRasterizerState(&desc, Some(&mut out))
                .map_err(|e| format!("CreateRasterizerState failed: {e}"))?;
            out.ok_or("missing rasterizer")?
        };

        let sampler = unsafe {
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_ANISOTROPIC,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxAnisotropy: 4,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut out = None;
            device
                .CreateSamplerState(&desc, Some(&mut out))
                .map_err(|e| format!("CreateSamplerState failed: {e}"))?;
            out.ok_or("missing sampler")?
        };

        let blend_normal = create_blend_state(
            &device,
            D3D11_BLEND_ONE,
            D3D11_BLEND_INV_SRC_ALPHA,
            D3D11_BLEND_ONE,
            D3D11_BLEND_INV_SRC_ALPHA,
        )?;
        let blend_multiply = create_blend_state(
            &device,
            D3D11_BLEND_DEST_COLOR,
            D3D11_BLEND_INV_SRC_ALPHA,
            D3D11_BLEND_ONE,
            D3D11_BLEND_INV_SRC_ALPHA,
        )?;
        let blend_screen = create_blend_state(
            &device,
            D3D11_BLEND_ONE,
            D3D11_BLEND_INV_SRC_COLOR,
            D3D11_BLEND_ONE,
            D3D11_BLEND_INV_SRC_ALPHA,
        )?;

        let cbuffer = unsafe {
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<LayerUniforms>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut out = None;
            device
                .CreateBuffer(&desc, None, Some(&mut out))
                .map_err(|e| format!("CreateBuffer cbuffer failed: {e}"))?;
            out.ok_or("missing cbuffer")?
        };

        let quad_mesh = build_d3d11_grid(&device, 1, 1)?;
        let soft_mesh = build_d3d11_grid(&device, 6, 12)?;

        let (layers, mouth_sprites, eye_sprites) = upload_outfit_resources(&device, outfit)?;
        let d2d_hud = if enable_d2d_hud {
            match D2DHudRenderer::new(&dxgi_device, &swap_chain, project_root, dpi_scale) {
                Ok(hud) => Some(hud),
                Err(err) => {
                    eprintln!("[Elaina Stage P3] D2D HUD init degraded: {err}");
                    None
                }
            }
        } else {
            None
        };

        Ok(Self {
            device,
            context,
            swap_chain,
            rtv: Some(rtv),
            width,
            height,
            vs,
            ps,
            input_layout,
            rasterizer,
            sampler,
            blend_normal,
            blend_multiply,
            blend_screen,
            cbuffer,
            quad_mesh,
            soft_mesh,
            layers,
            mouth_sprites,
            eye_sprites,
            bone_scratch: Vec::with_capacity(outfit.bones.len()),
            adapter_name,
            d2d_hud,
        })
    }

    pub fn reload_outfit(&mut self, outfit: &LoadedOutfit) -> Result<(), String> {
        // Release previous outfit GPU textures BEFORE uploading new ones to avoid 2x VRAM peaks.
        self.layers.clear();
        self.mouth_sprites.clear();
        self.eye_sprites.clear();
        unsafe {
            self.context.PSSetShaderResources(0, Some(&[None]));
            self.context.Flush();
        }
        let (layers, mouth_sprites, eye_sprites) = upload_outfit_resources(&self.device, outfit)?;
        self.layers = layers;
        self.mouth_sprites = mouth_sprites;
        self.eye_sprites = eye_sprites;
        Ok(())
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let _ = self.try_resize(width, height);
    }

    pub fn try_resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h && self.rtv.is_some() {
            return Ok(());
        }
        self.width = w;
        self.height = h;
        unsafe {
            if let Some(ref mut d2d) = self.d2d_hud {
                d2d.release_backbuffer();
            }
            self.context.OMSetRenderTargets(None, None);
            self.rtv = None;
            self.swap_chain
                .ResizeBuffers(
                    2,
                    w,
                    h,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    windows::Win32::Graphics::Dxgi::DXGI_SWAP_CHAIN_FLAG(0),
                )
                .map_err(|e| format!("DXGI ResizeBuffers({w}x{h}) failed: {e}"))?;
            let rtv = create_rtv(&self.device, &self.swap_chain)?;
            self.rtv = Some(rtv);
            if let Some(ref mut d2d) = self.d2d_hud {
                let _ = d2d.rebind_backbuffer(&self.swap_chain);
            }
        }
        Ok(())
    }

    pub fn render_frame(
        &mut self,
        outfit: &LoadedOutfit,
        motion: &MotionFrame,
        hud: Option<(&HudState, &HudLayout)>,
    ) -> Result<(), String> {
        let Some(ref rtv) = self.rtv else {
            return Err("D3D11 render target view missing after resize or device loss".into());
        };
        let vw = self.width as f32;
        let vh = self.height as f32;
        let char_vp = if let Some((_, lay)) = hud {
            [lay.char_rect.x, lay.char_rect.y, lay.char_rect.w, lay.char_rect.h]
        } else {
            [0.0, 0.0, vw, vh]
        };

        unsafe {
            let clear = [0.0f32, 0.0, 0.0, 0.0];
            self.context.ClearRenderTargetView(rtv, &clear);
            self.context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: vw,
                Height: vh,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            self.context.RSSetViewports(Some(&[vp]));
            self.context.RSSetState(&self.rasterizer);
            self.context.IASetInputLayout(&self.input_layout);
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);
            self.context
                .VSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            self.context
                .PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            self.context
                .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));

            let mut active_blend: Option<BlendMode> = None;
            let mut active_soft: Option<bool> = None;
            let stride = std::mem::size_of::<Vertex>() as u32;
            let offset = 0u32;

            let (stage_scale, stage_offset_x, stage_offset_y) =
                crate::motion::compute_stage_viewport_layout(outfit, char_vp);
            crate::motion::evaluate_bone_world_matrices_into(
                outfit,
                motion,
                stage_offset_x,
                stage_offset_y,
                stage_scale,
                char_vp[3],
                &mut self.bone_scratch,
            );

            for gpu_layer in &self.layers {
                let layer = &outfit.layers[gpu_layer.prepared_index];
                let draw = crate::motion::compute_layer_draw_with_bones(
                    outfit,
                    layer,
                    motion,
                    &self.bone_scratch,
                    stage_scale,
                    stage_offset_x,
                    stage_offset_y,
                );

                if draw.alpha > 0.004 {
                    if active_blend != Some(gpu_layer.blend_mode) {
                        let bs = match gpu_layer.blend_mode {
                            BlendMode::Normal => &self.blend_normal,
                            BlendMode::Multiply => &self.blend_multiply,
                            BlendMode::Screen => &self.blend_screen,
                        };
                        self.context.OMSetBlendState(bs, None, 0xFFFF_FFFF);
                        active_blend = Some(gpu_layer.blend_mode);
                    }

                    if active_soft != Some(gpu_layer.use_soft_mesh) {
                        let mesh = if gpu_layer.use_soft_mesh {
                            &self.soft_mesh
                        } else {
                            &self.quad_mesh
                        };
                        self.context.IASetVertexBuffers(
                            0,
                            1,
                            Some(&Some(mesh.vb.clone())),
                            Some(&stride),
                            Some(&offset),
                        );
                        self.context
                            .IASetIndexBuffer(&mesh.ib, DXGI_FORMAT_R16_UINT, 0);
                        active_soft = Some(gpu_layer.use_soft_mesh);
                    }

                    let srv = draw
                        .eye_override_key
                        .and_then(|(var, is_left)| {
                            self.eye_sprites
                                .iter()
                                .find(|(v, side_left, _)| *side_left == is_left && v == var)
                                .map(|(_, _, s)| &s.srv)
                        })
                        .unwrap_or(&gpu_layer.srv);

                    write_cbuffer(
                        &self.context,
                        &self.cbuffer,
                        draw.matrix,
                        draw.rect,
                        draw.alpha,
                        draw.soft_bend,
                        draw.wind_phase,
                        draw.pin_top_v,
                        draw.flutter_gain,
                        vw,
                        vh,
                    )?;
                    self.context
                        .PSSetShaderResources(0, Some(&[Some(srv.clone())]));
                    let count = if gpu_layer.use_soft_mesh {
                        self.soft_mesh.index_count
                    } else {
                        self.quad_mesh.index_count
                    };
                    self.context.DrawIndexed(count, 0, 0);
                }

                if let Some(overlay) = draw.mouth_overlay {
                    if overlay.alpha > 0.004 {
                        if let Some(sprite) = self.mouth_sprites.get(overlay.variant_key) {
                            if active_blend != Some(BlendMode::Normal) {
                                self.context
                                    .OMSetBlendState(&self.blend_normal, None, 0xFFFF_FFFF);
                                active_blend = Some(BlendMode::Normal);
                            }
                            if active_soft != Some(false) {
                                self.context.IASetVertexBuffers(
                                    0,
                                    1,
                                    Some(&Some(self.quad_mesh.vb.clone())),
                                    Some(&stride),
                                    Some(&offset),
                                );
                                self.context.IASetIndexBuffer(
                                    &self.quad_mesh.ib,
                                    DXGI_FORMAT_R16_UINT,
                                    0,
                                );
                                active_soft = Some(false);
                            }
                            write_cbuffer(
                                &self.context,
                                &self.cbuffer,
                                overlay.matrix,
                                overlay.rect,
                                overlay.alpha,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                vw,
                                vh,
                            )?;
                            self.context
                                .PSSetShaderResources(0, Some(&[Some(sprite.srv.clone())]));
                            self.context.DrawIndexed(self.quad_mesh.index_count, 0, 0);
                        }
                    }
                }
            }

            self.context.OMSetRenderTargets(None, None);
            if let (Some(ref mut d2d), Some((hud_state, hud_layout))) = (&mut self.d2d_hud, hud) {
                if let Err(err) = d2d.render(hud_state, hud_layout) {
                    eprintln!("[Elaina Stage P3] D2D HUD draw error: {err}");
                }
            }

            let hr = self.swap_chain.Present(1, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0));
            if hr.is_err() {
                let removed_reason = self.device.GetDeviceRemovedReason();
                return Err(format!(
                    "DXGI Present failed: {hr:?} (device_removed_reason={removed_reason:?})"
                ));
            }
        }
        Ok(())
    }
}

fn create_rtv(
    device: &ID3D11Device,
    swap_chain: &IDXGISwapChain1,
) -> Result<ID3D11RenderTargetView, String> {
    unsafe {
        let back_buffer: ID3D11Texture2D = swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("GetBuffer(0) failed: {e}"))?;
        let mut out = None;
        device
            .CreateRenderTargetView(&back_buffer, None, Some(&mut out))
            .map_err(|e| format!("CreateRenderTargetView failed: {e}"))?;
        out.ok_or_else(|| "missing rtv".into())
    }
}

fn compile_hlsl(source: &str, entry: &str, target: &str) -> Result<ID3DBlob, String> {
    let entry_c = std::ffi::CString::new(entry).unwrap();
    let target_c = std::ffi::CString::new(target).unwrap();
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let res = unsafe {
        D3DCompile(
            source.as_ptr() as *const _,
            source.len(),
            None,
            None,
            None,
            windows::core::PCSTR(entry_c.as_ptr() as *const u8),
            windows::core::PCSTR(target_c.as_ptr() as *const u8),
            1 << 15, // D3DCOMPILE_OPTIMIZATION_LEVEL3
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = res {
        let msg = errors
            .as_ref()
            .map(|b| String::from_utf8_lossy(blob_bytes(b)).into_owned())
            .unwrap_or_default();
        return Err(format!("D3DCompile {entry} failed: {e} {msg}"));
    }
    code.ok_or_else(|| format!("D3DCompile {entry} produced no blob"))
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
    }
}

fn create_blend_state(
    device: &ID3D11Device,
    src: windows::Win32::Graphics::Direct3D11::D3D11_BLEND,
    dst: windows::Win32::Graphics::Direct3D11::D3D11_BLEND,
    src_a: windows::Win32::Graphics::Direct3D11::D3D11_BLEND,
    dst_a: windows::Win32::Graphics::Direct3D11::D3D11_BLEND,
) -> Result<ID3D11BlendState, String> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        SrcBlend: src,
        DestBlend: dst,
        BlendOp: D3D11_BLEND_OP_ADD,
        SrcBlendAlpha: src_a,
        DestBlendAlpha: dst_a,
        BlendOpAlpha: D3D11_BLEND_OP_ADD,
        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    unsafe {
        let mut out = None;
        device
            .CreateBlendState(&desc, Some(&mut out))
            .map_err(|e| format!("CreateBlendState failed: {e}"))?;
        out.ok_or_else(|| "missing blend state".into())
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn write_cbuffer(
    context: &ID3D11DeviceContext,
    cbuffer: &ID3D11Buffer,
    mat: Mat2D,
    rect: [f32; 4],
    alpha: f32,
    soft_bend: f32,
    wind_phase: f32,
    pin_top_v: f32,
    flutter_gain: f32,
    vw: f32,
    vh: f32,
) -> Result<(), String> {
    let uniform = LayerUniforms {
        mat_row0: [mat.a, mat.b, mat.tx, vw],
        mat_row1: [mat.c, mat.d, mat.ty, vh],
        rect,
        params: [alpha, soft_bend, wind_phase, pin_top_v],
        deform: [flutter_gain, 0.0, 0.0, 0.0],
    };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    context
        .Map(cbuffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
        .map_err(|e| format!("Map cbuffer failed: {e}"))?;
    std::ptr::copy_nonoverlapping(
        bytemuck::bytes_of(&uniform).as_ptr(),
        mapped.pData as *mut u8,
        std::mem::size_of::<LayerUniforms>(),
    );
    context.Unmap(cbuffer, 0);
    Ok(())
}

type UploadedOutfit = (
    Vec<D3D11Layer>,
    HashMap<String, D3D11Sprite>,
    Vec<(String, bool, D3D11Sprite)>,
);

fn upload_outfit_resources(
    device: &ID3D11Device,
    outfit: &LoadedOutfit,
) -> Result<UploadedOutfit, String> {
    let mut layers = Vec::with_capacity(outfit.layers.len());
    for (idx, layer) in outfit.layers.iter().enumerate() {
        layers.push(upload_d3d11_layer(device, idx, layer)?);
    }
    let mut mouth_sprites = HashMap::with_capacity(outfit.mouth_variants.len());
    for (key, sprite) in &outfit.mouth_variants {
        mouth_sprites.insert(key.clone(), upload_d3d11_mips(device, &sprite.filename, &sprite.mips)?);
    }
    let mut eye_sprites = Vec::with_capacity(outfit.eye_variants.len());
    for (key, sprite) in &outfit.eye_variants {
        if let Some((variant, side)) = key.split_once(':') {
            let is_left = side == "left";
            eye_sprites.push((
                variant.to_string(),
                is_left,
                upload_d3d11_mips(device, &sprite.filename, &sprite.mips)?,
            ));
        }
    }
    Ok((layers, mouth_sprites, eye_sprites))
}

fn upload_d3d11_mips(
    device: &ID3D11Device,
    label: &str,
    mips: &[MipLevel],
) -> Result<D3D11Sprite, String> {
    let base = mips.first().ok_or_else(|| format!("empty mips for {label}"))?;
    let desc = D3D11_TEXTURE2D_DESC {
        Width: base.width,
        Height: base.height,
        MipLevels: mips.len() as u32,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let subresources: Vec<D3D11_SUBRESOURCE_DATA> = mips
        .iter()
        .map(|mip| D3D11_SUBRESOURCE_DATA {
            pSysMem: mip.rgba.as_ptr() as *const _,
            SysMemPitch: mip.width * 4,
            SysMemSlicePitch: 0,
        })
        .collect();
    let tex = unsafe {
        let mut out = None;
        device
            .CreateTexture2D(&desc, Some(subresources.as_ptr()), Some(&mut out))
            .map_err(|e| format!("CreateTexture2D {label} failed: {e}"))?;
        out.ok_or("missing texture")?
    };
    let srv = unsafe {
        let mut out = None;
        device
            .CreateShaderResourceView(&tex, None, Some(&mut out))
            .map_err(|e| format!("CreateShaderResourceView {label} failed: {e}"))?;
        out.ok_or("missing srv")?
    };
    Ok(D3D11Sprite { srv, _tex: tex })
}

fn upload_d3d11_layer(
    device: &ID3D11Device,
    prepared_index: usize,
    layer: &PreparedLayer,
) -> Result<D3D11Layer, String> {
    let sprite = upload_d3d11_mips(device, &layer.name, &layer.mips)?;
    Ok(D3D11Layer {
        prepared_index,
        blend_mode: layer.blend_mode,
        use_soft_mesh: layer.flags.use_soft_mesh,
        srv: sprite.srv,
        _tex: sprite._tex,
    })
}

fn build_d3d11_grid(device: &ID3D11Device, cols: u16, rows: u16) -> Result<D3D11Mesh, String> {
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

    let v_bytes: &[u8] = bytemuck::cast_slice(&vertices);
    let i_bytes: &[u8] = bytemuck::cast_slice(&indices);

    let vb = unsafe {
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: v_bytes.len() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
            ..Default::default()
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: v_bytes.as_ptr() as *const _,
            ..Default::default()
        };
        let mut out = None;
        device
            .CreateBuffer(&desc, Some(&init), Some(&mut out))
            .map_err(|e| format!("CreateBuffer vb failed: {e}"))?;
        out.ok_or("missing vb")?
    };

    let ib = unsafe {
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: i_bytes.len() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_INDEX_BUFFER.0 as u32,
            ..Default::default()
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: i_bytes.as_ptr() as *const _,
            ..Default::default()
        };
        let mut out = None;
        device
            .CreateBuffer(&desc, Some(&init), Some(&mut out))
            .map_err(|e| format!("CreateBuffer ib failed: {e}"))?;
        out.ok_or("missing ib")?
    };

    Ok(D3D11Mesh {
        vb,
        ib,
        index_count: indices.len() as u32,
    })
}
