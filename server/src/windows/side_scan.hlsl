// How black the sides of the desktop are: for each horizontal band, the black pixels before the
// first lit one, from the left then from the right.

Texture2D<float4> desktop : register(t0);
// BANDS distances from the left, then BANDS from the right. NONE when the band is all black.
RWBuffer<uint> distances : register(u0);

cbuffer Params : register(b0)
{
    uint2 size;
    // The brightest value still black, in the desktop's own encoding.
    float black;
    uint bands;
};

static const uint NONE = 0xFFFFFFFF;
// side_scan.rs's GROUP_WIDTH and ROW_STEP: each group reads a part of one row in ROW_STEP.
#define GROUP_WIDTH 64
#define ROW_STEP 4

groupshared uint first_lit;
groupshared uint after_last_lit;

[numthreads(GROUP_WIDTH, 1, 1)]
void main(uint3 id : SV_DispatchThreadID, uint index : SV_GroupIndex)
{
    if (index == 0)
    {
        first_lit = NONE;
        after_last_lit = 0;
    }
    GroupMemoryBarrierWithGroupSync();

    uint2 position = uint2(id.x, id.y * ROW_STEP);
    if (position.x < size.x)
    {
        float3 color = desktop[position].rgb;
        if (max(color.r, max(color.g, color.b)) > black)
        {
            InterlockedMin(first_lit, position.x);
            InterlockedMax(after_last_lit, position.x + 1);
        }
    }
    GroupMemoryBarrierWithGroupSync();

    if (index == 0 && first_lit != NONE)
    {
        uint band = position.y * bands / size.y;
        InterlockedMin(distances[band], first_lit);
        InterlockedMin(distances[bands + band], size.x - after_last_lit);
    }
}
