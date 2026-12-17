// Conversion YCbCr biplanaire -> R'G'B', sur un triangle qui couvre tout le calque.
// La matrice et le décalage viennent de `Planes::conversion` (render.rs). En HDR, le PQ reste tel quel.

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

fragment float4 ycbcr_fragment(VertexOut in [[stage_in]],
                               texture2d<float> luma [[texture(0)]],
                               texture2d<float> chroma [[texture(1)]],
                               constant Conversion &conversion [[buffer(0)]]) {
    constexpr sampler bilinear(filter::linear, address::clamp_to_edge);
    float3 ycbcr = float3(luma.sample(bilinear, in.uv).r, chroma.sample(bilinear, in.uv).rg);
    float3 rgb = conversion.to_rgb * (ycbcr - conversion.offset);
    return float4(saturate(rgb), 1.0);
}
