struct LayerUniforms {
    // [a, b, tx, viewport_w]
    mat_row0: vec4<f32>,
    // [c, d, ty, viewport_h]
    mat_row1: vec4<f32>,
    // [dx, dy, dw, dh]
    rect: vec4<f32>,
    // [alpha, soft_bend, wind_phase, pin_top_v]
    params: vec4<f32>,
    // [flutter_gain, 0, 0, 0]
    deform: vec4<f32>,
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

    // Partitioned soft_strip: vertices at/above pin_top_v remain 100% locked (e.g. cloak shoulders).
    let soft_bend = u.params.y;
    let wind_phase = u.params.z;
    let pin_top_v = clamp(u.params.w, 0.0, 1.0);
    let flutter_gain = u.deform.x;

    let free_t = clamp((uv.y - pin_top_v) / max(1.0 - pin_top_v, 0.001), 0.0, 1.0);
    let bend_curve = free_t * free_t;
    let free_h = dh * max(1.0 - pin_top_v, 0.15);

    let edge_factor = 0.65 + 0.70 * abs(uv.x - 0.5) * 2.0;
    let sway_dx = soft_bend * bend_curve * free_h * 0.62;
    let flutter_wave = sin(wind_phase + free_t * 2.6 + uv.x * 2.4) * 0.65
        + sin(wind_phase * 1.63 - free_t * 1.8 + uv.x * 4.1) * 0.35;
    let flutter_amp = (0.0045 + abs(soft_bend) * 0.16) * flutter_gain;
    let flutter_dx = flutter_wave * flutter_amp * bend_curve * edge_factor * free_h;
    let flutter_dy = cos(wind_phase * 0.92 + uv.x * 3.14159265) * flutter_amp * 0.32 * bend_curve * free_h;

    let lx = dx + uv.x * dw + sway_dx + flutter_dx;
    let ly = dy + uv.y * dh + flutter_dy;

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
