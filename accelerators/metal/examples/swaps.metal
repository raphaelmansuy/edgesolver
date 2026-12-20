#include <metal_stdlib>
using namespace metal;

// Each row has the external machine times around a pair and the
// release, processing and delivery times for each of its two jobs.
kernel void swap_cost(device const uint4 *rows [[buffer(0)]],
                      device uint *out [[buffer(1)]],
                      constant uint &count [[buffer(2)]],
                      uint i [[thread_position_in_grid]]) {
    if (i >= count) return;
    uint4 a=rows[2*i], b=rows[2*i+1];
    uint end_y=max(a.x,b.y)+b.z;
    uint end_x=max(end_y,a.y)+a.z;
    out[i]=max(end_y+b.w,end_x+max(a.w,b.x));
}
