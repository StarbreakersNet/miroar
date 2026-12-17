// Conversion YCbCr biplanaire -> R'G'B', sur un triangle qui couvre tout le calque.
// La matrice, le décalage et l'échelle du PQ viennent de `Planes::conversion` (render.rs).
// En HDR (pq_scale > 0), le PQ est décodé en lumière linéaire où 1.0 est le blanc SDR de Windows.

#include <metal_stdlib>
using namespace metal;

struct VertexOut {
    float4 position [[position]];
    float2 uv;
};

struct Conversion {
    float3x3 to_rgb;
    float3 offset;
    float pq_scale;
};

// Courbe PQ (SMPTE ST 2084) inversée : 1.0 vaut 10 000 nits.
float3 pq_to_linear(float3 encoded) {
    const float m1 = 0.1593017578125;
    const float m2 = 78.84375;
    const float c1 = 0.8359375;
    const float c2 = 18.8515625;
    const float c3 = 18.6875;
    float3 p = pow(encoded, 1.0 / m2);
    return pow(max(p - c1, 0.0) / (c2 - c3 * p), 1.0 / m1);
}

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
    float3 rgb = saturate(conversion.to_rgb * (ycbcr - conversion.offset));
    if (conversion.pq_scale > 0.0) {
        rgb = pq_to_linear(rgb) * conversion.pq_scale;
    }
    return float4(rgb, 1.0);
}
