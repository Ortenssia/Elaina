struct LayerUniforms {
    // [a, b, tx, viewport_w]
    mat_row0: vec4<f32>,
    // [c, d, ty, viewport_h]
    mat_row1: vec4<f32>,
    // [dx, dy, dw, dh]
    rect: vec4<f32>,
    // [alpha, soft_bend, wind_phase, _pad]
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: LayerUniforms;

@group(1) @binding(0)
var layer_tex: texture_2d<f32>;

@group(1) @binding(1)
var layer_sampler: sampler;

struct VertexInput {
    @location(0) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let uv = input.uv;
    let dx = u.rect.x;
    let dy = u.rect.y;
    let dw = u.rect.z;
    let dh = u.rect.w;

    // Smooth quadratic bend anchored at crown/waist (uv.y = 0) + subtle phase wave
    let soft_bend = u.params.y;
    let wind_phase = u.params.z;
    let bend_curve = uv.y * uv.y;
    let bend_dx = soft_bend * bend_curve * dh * 0.52
        + sin(wind_phase + uv.y * 2.3 + uv.x * 0.9) * abs(soft_bend) * uv.y * dh * 0.10;

    let lx = dx + uv.x * dw + bend_dx;
    let ly = dy + uv.y * dh;

    let px = u.mat_row0.x * lx + u.mat_row1.x * ly + u.mat_row0.z;
    let py = u.mat_row0.y * lx + u.mat_row1.y * ly + u.mat_row1.z;

    let vw = max(u.mat_row0.w, 1.0);
    let vh = max(u.mat_row1.w, 1.0);

    var out: VertexOutput;
    out.clip_pos = vec4<f32>(
        (px / vw) * 2.0 - 1.0,
        1.0 - (py / vh) * 2.0,
        0.0,
        1.0,
    );
    out.uv = uv;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Textures are premultiplied RGBA8 with Lanczos-2 mipmaps; slight negative LOD bias
    // keeps fine anime lineart and eyes crisp on HiDPI screens without shimmering.
    let sampled = textureSampleBias(layer_tex, layer_sampler, input.uv, -0.45);
    let alpha = u.params.x;
    return sampled * alpha;
}
