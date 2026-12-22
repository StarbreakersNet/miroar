// Biplanar YCbCr -> R'G'B' conversion, on a triangle covering the whole layer.
// The matrix and the offset come from `Planes::conversion` (render.rs). In HDR, the PQ signal stays as is.

#include <metal_stdlib>
using namespace metal;

struct VertexOut {
    float4 position [[position]];
    float2 uv;
};

struct Conversion {
    float3x3 to_rgb;
    float3 offset;
};

vertex VertexOut fullscreen_vertex(uint id [[vertex_id]]) {
    float2 uv = float2(float((id << 1) & 2u), float(id & 2u));
    VertexOut out;
    out.position = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

static float3 picture(float2 uv, texture2d<float> luma, texture2d<float> chroma, constant Conversion &conversion) {
    constexpr sampler bilinear(filter::linear, address::clamp_to_edge);
    float3 ycbcr = float3(luma.sample(bilinear, uv).r, chroma.sample(bilinear, uv).rg);
    return saturate(conversion.to_rgb * (ycbcr - conversion.offset));
}

fragment float4 ycbcr_fragment(VertexOut in [[stage_in]],
                               texture2d<float> luma [[texture(0)]],
                               texture2d<float> chroma [[texture(1)]],
                               constant Conversion &conversion [[buffer(0)]]) {
    return float4(picture(in.uv, luma, chroma, conversion), 1.0);
}
