// The host's windows alone, while its desktop is hidden: compiled after ycbcr.metal, whose conversion it
// uses. The layer has the stream's size, so that a fragment's position is in stream pixels.

// `Shape` in render.rs.
struct Shape {
    float2 origin;
    float2 size;
    float radius;
    float opacity;
    // Drawn around the rectangle, for its shadow.
    float margin;
    float padding;
};

struct ShapeOut {
    float4 position [[position]];
    float2 origin [[flat]];
    float2 size [[flat]];
    float radius [[flat]];
    float opacity [[flat]];
};

vertex ShapeOut shape_vertex(uint id [[vertex_id]],
                             uint instance [[instance_id]],
                             constant Shape *shapes [[buffer(0)]],
                             constant float2 &stream_size [[buffer(1)]]) {
    Shape shape = shapes[instance];
    float2 corner = float2(float(id & 1u), float(id >> 1));
    float2 pixel = shape.origin - shape.margin + corner * (shape.size + 2.0 * shape.margin);
    ShapeOut out;
    out.position = float4(pixel / stream_size * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    out.origin = shape.origin;
    out.size = shape.size;
    out.radius = shape.radius;
    out.opacity = shape.opacity;
    return out;
}

// Signed distance to a rounded rectangle, negative inside.
static float outline_distance(float2 pixel, float2 origin, float2 size, float radius) {
    float2 from_corner = abs(pixel - origin - size * 0.5) - size * 0.5 + radius;
    return length(max(from_corner, 0.0)) + min(max(from_corner.x, from_corner.y), 0.0) - radius;
}

// Premultiplied, as Core Animation expects of a layer that is not opaque.
fragment float4 window_fragment(ShapeOut in [[stage_in]],
                                texture2d<float> luma [[texture(0)]],
                                texture2d<float> chroma [[texture(1)]],
                                constant Conversion &conversion [[buffer(0)]],
                                constant float2 &stream_size [[buffer(1)]]) {
    float inside = saturate(0.5 - outline_distance(in.position.xy, in.origin, in.size, in.radius));
    float opacity = inside * in.opacity;
    return float4(picture(in.position.xy / stream_size, luma, chroma, conversion) * opacity, opacity);
}

// A soft shadow falling below the window, and a thin line around it.
fragment float4 shadow_fragment(ShapeOut in [[stage_in]]) {
    const float reach = 36.0;
    const float fall = 8.0;
    float2 raised = in.position.xy - float2(0.0, fall);
    float away = max(outline_distance(raised, in.origin, in.size, in.radius) + fall, 0.0);
    float soft = saturate(1.0 - away / reach);
    float line = saturate(1.5 - outline_distance(in.position.xy, in.origin, in.size, in.radius));
    return float4(0.0, 0.0, 0.0, max(soft * soft * 0.35, line * 0.35) * in.opacity);
}

// The picture already has the pointer: its mask only keeps the desktop around it out.
fragment float4 cursor_fragment(ShapeOut in [[stage_in]],
                                texture2d<float> luma [[texture(0)]],
                                texture2d<float> chroma [[texture(1)]],
                                texture2d<float> mask [[texture(2)]],
                                constant Conversion &conversion [[buffer(0)]],
                                constant float2 &stream_size [[buffer(1)]]) {
    constexpr sampler bilinear(filter::linear, address::clamp_to_edge);
    float opacity = mask.sample(bilinear, (in.position.xy - in.origin) / in.size).r * in.opacity;
    return float4(picture(in.position.xy / stream_size, luma, chroma, conversion) * opacity, opacity);
}
