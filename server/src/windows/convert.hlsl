// Image du bureau (BGRA) + pointeur -> plans YUV que lit NVENC, dans une seule texture (voir color.rs).
// Compilé à l'ouverture du flux par D3DCompile (cs_5_0) ; Params suit Constants dans convert.rs.

Texture2D<float4> desktop : register(t0);
Texture2D<float4> cursor : register(t1);
RWTexture2D<uint> planes : register(u0);

cbuffer Params : register(b0)
{
    int2 cursor_origin;
    uint2 cursor_size;
    uint cursor_mode;
    uint is_444;
    uint max_value;
    uint shift;
    float4 y_coef;
    float4 u_coef;
    float4 v_coef;
};

static const uint CURSOR_NONE = 0;
static const uint CURSOR_BLEND = 1;

float3 xor_color(float3 screen, float3 mask)
{
    uint3 a = (uint3)round(saturate(screen) * 255.0);
    uint3 b = (uint3)round(saturate(mask) * 255.0);
    return (float3)(a ^ b) / 255.0;
}

float3 with_cursor(float3 screen, int2 position)
{
    int2 local = position - cursor_origin;
    if (cursor_mode == CURSOR_NONE || any(local < 0) || any(local >= (int2)cursor_size))
        return screen;
    float4 shape = cursor.Load(int3(local, 0));
    if (cursor_mode == CURSOR_BLEND)
        return lerp(screen, shape.rgb, shape.a);
    return shape.a > 0.5 ? shape.rgb : xor_color(screen, shape.rgb);
}

float3 pixel(int2 position)
{
    return with_cursor(desktop.Load(int3(position, 0)).rgb, position);
}

uint quantize(float3 rgb, float4 coef)
{
    float value = clamp(round(dot(rgb, coef.xyz) + coef.w), 0.0, (float)max_value);
    return (uint)value << shift;
}

[numthreads(16, 16, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint width, height;
    desktop.GetDimensions(width, height);
    if (id.x >= width || id.y >= height)
        return;
    float3 rgb = pixel(int2(id.xy));
    planes[id.xy] = quantize(rgb, y_coef);
    if (is_444)
    {
        planes[uint2(id.x, id.y + height)] = quantize(rgb, u_coef);
        planes[uint2(id.x, id.y + 2 * height)] = quantize(rgb, v_coef);
    }
    else if ((id.x & 1) == 0 && (id.y & 1) == 0)
    {
        // 4:2:0 : un fil sur quatre moyenne son bloc 2×2 et écrit U puis V, entrelacés (NV12, P010).
        float3 block = rgb + pixel(int2(id.x + 1, id.y)) + pixel(int2(id.x, id.y + 1)) + pixel(int2(id.x + 1, id.y + 1));
        uint row = height + id.y / 2;
        planes[uint2(id.x, row)] = quantize(block * 0.25, u_coef);
        planes[uint2(id.x + 1, row)] = quantize(block * 0.25, v_coef);
    }
}
