cbuffer LayerUniforms : register(b0) {
    float4 mat_row0; // [a, b, tx, viewport_w]
    float4 mat_row1; // [c, d, ty, viewport_h]
    float4 rect;     // [dx, dy, dw, dh]
    float4 params;   // [alpha, soft_bend, wind_phase, 0]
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
    float bend_curve = uv.y * uv.y;
    float bend_dx = soft_bend * bend_curve * dh * 0.52
        + sin(wind_phase + uv.y * 2.3 + uv.x * 0.9) * abs(soft_bend) * uv.y * dh * 0.10;

    float lx = dx + uv.x * dw + bend_dx;
    float ly = dy + uv.y * dh;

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
