cbuffer LayerUniforms : register(b0) {
    float4 mat_row0; // [a, b, tx, viewport_w]
    float4 mat_row1; // [c, d, ty, viewport_h]
    float4 rect;     // [dx, dy, dw, dh]
    float4 params;   // [alpha, soft_bend, wind_phase, pin_top_v]
    float4 deform;   // [flutter_gain, 0, 0, 0]
};

Texture2D layer_tex : register(t0);
SamplerState layer_sampler : register(s0);

struct VSInput {
    float2 uv : TEXCOORD0;
};

struct VSOutput {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};

VSOutput vs_main(VSInput input) {
    float2 uv = input.uv;
    float dx = rect.x;
    float dy = rect.y;
    float dw = rect.z;
    float dh = rect.w;

    float soft_bend = params.y;
    float wind_phase = params.z;
    float pin_top_v = saturate(params.w);
    float flutter_gain = deform.x;

    // Partitioned soft_strip: vertices at/above pin_top_v remain 100% locked (e.g. cloak shoulders).
    float free_t = saturate((uv.y - pin_top_v) / max(1.0 - pin_top_v, 0.001));
    float bend_curve = free_t * free_t;
    float free_h = dh * max(1.0 - pin_top_v, 0.15);

    float edge_factor = 0.65 + 0.70 * abs(uv.x - 0.5) * 2.0;
    float sway_dx = soft_bend * bend_curve * free_h * 0.62;
    float flutter_wave = sin(wind_phase + free_t * 2.6 + uv.x * 2.4) * 0.65
        + sin(wind_phase * 1.63 - free_t * 1.8 + uv.x * 4.1) * 0.35;
    float flutter_amp = (0.0045 + abs(soft_bend) * 0.16) * flutter_gain;
    float flutter_dx = flutter_wave * flutter_amp * bend_curve * edge_factor * free_h;
    float flutter_dy = cos(wind_phase * 0.92 + uv.x * 3.14159265) * flutter_amp * 0.32 * bend_curve * free_h;

    float lx = dx + uv.x * dw + sway_dx + flutter_dx;
    float ly = dy + uv.y * dh + flutter_dy;

    float px = mat_row0.x * lx + mat_row1.x * ly + mat_row0.z;
    float py = mat_row0.y * lx + mat_row1.y * ly + mat_row1.z;

    float vw = max(mat_row0.w, 1.0);
    float vh = max(mat_row1.w, 1.0);

    VSOutput output;
    output.pos = float4(
        (px / vw) * 2.0 - 1.0,
        1.0 - (py / vh) * 2.0,
        0.0,
        1.0
    );
    output.uv = uv;
    return output;
}

float4 ps_main(VSOutput input) : SV_TARGET {
    float4 sampled = layer_tex.SampleBias(layer_sampler, input.uv, -0.72);
    return sampled * params.x;
}
