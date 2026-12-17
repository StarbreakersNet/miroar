// Desktop image + pointer -> YUV read by the encoder (see color.rs). Compiled when the stream opens
// by D3DCompile (cs_5_0); Params matches Constants in convert.rs. Entry points: `main` writes NVENC's
// planes into a single texture, `video_420` the planes of an NV12 or P010 texture, `video_444` the
// samples of an AYUV or Y410 texture (AMD and Intel encoders read these formats as they are).
//
// The stream can be smaller than the desktop: each stream pixel then averages up to 4 × 4 desktop
// pixels spread over its footprint (an exact box filter for whole ratios such as 2:1).
//
// The desktop arrives as 8-bit BGRA sRGB (SDR display), or as linear scRGB FP16 (HDR display:
// 1.0 = 80 nits, SDR app white at sdr_white_nits). The pointer is blended in the
// sRGB domain, relative to SDR white, as Windows draws it.

Texture2D<float4> desktop : register(t0);
Texture2D<float4> cursor : register(t1);
RWTexture2D<uint> planes : register(u0);
RWTexture2D<uint> luma : register(u1);
RWTexture2D<uint2> chroma : register(u2);
// AYUV or Y410 viewed as R32_UINT: the shader packs the samples itself.
RWTexture2D<uint> packed : register(u3);

cbuffer Params : register(b0)
{
    int2 cursor_origin;
    uint2 cursor_size;
    uint cursor_mode;
    uint is_444;
    uint max_value;
    uint shift;
    uint is_linear_input;
    uint is_pq_output;
    float sdr_white_nits;
    uint packing;
    float4 y_coef;
    float4 u_coef;
    float4 v_coef;
    uint2 output_size;
    float2 source_scale;
};

static const uint CURSOR_NONE = 0;
static const uint CURSOR_BLEND = 1;
static const uint PACKING_AYUV = 1;
static const float SCRGB_WHITE_NITS = 80.0;
static const float PQ_PEAK_NITS = 10000.0;
static const uint MAX_TAPS = 4;

static const float3x3 BT709_TO_BT2020 = {
    0.627404, 0.329283, 0.043313,
    0.069097, 0.919540, 0.011362,
    0.016391, 0.088013, 0.895595
};

// sRGB curve extended beyond 1 and below 0 (HDR highlights, colors outside the sRGB gamut).
float3 srgb_encode(float3 linear_value)
{
    float3 a = abs(linear_value);
    float3 encoded = a <= 0.0031308 ? a * 12.92 : 1.055 * pow(a, 1.0 / 2.4) - 0.055;
    return sign(linear_value) * encoded;
}

float3 srgb_decode(float3 encoded)
{
    float3 a = abs(encoded);
    float3 linear_value = a <= 0.04045 ? a / 12.92 : pow((a + 0.055) / 1.055, 2.4);
    return sign(encoded) * linear_value;
}

float3 pq_encode(float3 nits)
{
    const float m1 = 0.1593017578125;
    const float m2 = 78.84375;
    const float c1 = 0.8359375;
    const float c2 = 18.8515625;
    const float c3 = 18.6875;
    float3 p = pow(saturate(nits / PQ_PEAK_NITS), m1);
    return pow((c1 + c2 * p) / (1.0 + c3 * p), m2);
}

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

// sRGB value relative to SDR white: 1 is a window's white, beyond it HDR highlights.
float3 desktop_pixel(int2 position)
{
    float3 value = desktop.Load(int3(position, 0)).rgb;
    if (is_linear_input)
        return srgb_encode(value * (SCRGB_WHITE_NITS / sdr_white_nits));
    return value;
}

float3 to_output(float3 encoded)
{
    if (!is_linear_input && !is_pq_output)
        return encoded;
    float3 linear_value = srgb_decode(encoded);
    if (is_pq_output)
        return pq_encode(max(mul(BT709_TO_BT2020, linear_value), 0.0) * sdr_white_nits);
    // SDR stream from an HDR desktop: highlights clipped keeping the hue, colors brought back to sRGB.
    linear_value = max(linear_value, 0.0);
    float peak = max(max(linear_value.r, linear_value.g), linear_value.b);
    return srgb_encode(linear_value / max(peak, 1.0));
}

float3 pixel(int2 position)
{
    return to_output(with_cursor(desktop_pixel(position), position));
}

uint taps(float scale)
{
    return clamp((uint)ceil(scale - 0.001), 1u, MAX_TAPS);
}

// A stream pixel: the desktop pixel at the same place, or the average over its footprint.
float3 stream_pixel(int2 position)
{
    if (all(source_scale <= 1.0))
        return pixel(position);
    uint2 count = uint2(taps(source_scale.x), taps(source_scale.y));
    float2 origin = (float2)position * source_scale;
    float2 step = source_scale / (float2)count;
    float3 sum = 0.0;
    for (uint j = 0; j < count.y; j++)
    {
        for (uint i = 0; i < count.x; i++)
            sum += pixel(int2(origin + step * (float2(i, j) + 0.5)));
    }
    return sum / (float)(count.x * count.y);
}

uint quantize(float3 rgb, float4 coef)
{
    float value = clamp(round(dot(rgb, coef.xyz) + coef.w), 0.0, (float)max_value);
    return (uint)value << shift;
}

[numthreads(16, 16, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint width = output_size.x;
    uint height = output_size.y;
    if (id.x >= width || id.y >= height)
        return;
    float3 rgb = stream_pixel(int2(id.xy));
    planes[id.xy] = quantize(rgb, y_coef);
    if (is_444)
    {
        planes[uint2(id.x, id.y + height)] = quantize(rgb, u_coef);
        planes[uint2(id.x, id.y + 2 * height)] = quantize(rgb, v_coef);
    }
    else if ((id.x & 1) == 0 && (id.y & 1) == 0)
    {
        // 4:2:0: one thread in four averages its 2×2 block and writes U then V, interleaved (NV12, P010).
        float3 block = rgb + stream_pixel(int2(id.x + 1, id.y)) + stream_pixel(int2(id.x, id.y + 1))
            + stream_pixel(int2(id.x + 1, id.y + 1));
        uint row = height + id.y / 2;
        planes[uint2(id.x, row)] = quantize(block * 0.25, u_coef);
        planes[uint2(id.x + 1, row)] = quantize(block * 0.25, v_coef);
    }
}

[numthreads(16, 16, 1)]
void video_420(uint3 id : SV_DispatchThreadID)
{
    uint width = output_size.x;
    uint height = output_size.y;
    if (id.x >= width || id.y >= height)
        return;
    float3 rgb = stream_pixel(int2(id.xy));
    luma[id.xy] = quantize(rgb, y_coef);
    if ((id.x & 1) == 0 && (id.y & 1) == 0)
    {
        // One thread in four averages its 2x2 block.
        float3 block = rgb + stream_pixel(int2(id.x + 1, id.y)) + stream_pixel(int2(id.x, id.y + 1))
            + stream_pixel(int2(id.x + 1, id.y + 1));
        block *= 0.25;
        chroma[id.xy / 2] = uint2(quantize(block, u_coef), quantize(block, v_coef));
    }
}

// AYUV: V, U, Y, A from the lowest byte. Y410: U, Y, V on 10 bits each from the lowest bits, A on 2.
[numthreads(16, 16, 1)]
void video_444(uint3 id : SV_DispatchThreadID)
{
    uint width = output_size.x;
    uint height = output_size.y;
    if (id.x >= width || id.y >= height)
        return;
    float3 rgb = stream_pixel(int2(id.xy));
    uint y = quantize(rgb, y_coef);
    uint u = quantize(rgb, u_coef);
    uint v = quantize(rgb, v_coef);
    if (packing == PACKING_AYUV)
        packed[id.xy] = v | (u << 8) | (y << 16) | (0xFFu << 24);
    else
        packed[id.xy] = u | (y << 10) | (v << 20) | (0x3u << 30);
}
