#include <metal_stdlib>
using namespace metal;

// A threadgroup owns one 16x16 output tile. The grid for a pivot has
// three ordered dispatches: diagonal, strips, then the remaining tiles.
kernel void closure(device ushort *d [[buffer(0)]],
                    constant uint4 &args [[buffer(1)]],
                    uint2 tile [[threadgroup_position_in_grid]],
                    uint2 t [[thread_position_in_threadgroup]]) {
    const uint n=args.x, p=args.y, phase=args.z;
    uint row=tile.y, col=tile.x;
    if (phase==0) { row=p; col=p; }
    else if (phase==1) {
        uint other=tile.x+(tile.x>=p?1:0);
        row=tile.y==0?p:other;
        col=tile.y==0?other:p;
    } else {
        if(row>=p) row++;
        if(col>=p) col++;
    }
    uint y=t.y, x=t.x;
    uint i=row*16+y, j=col*16+x;
    threadgroup ushort a[16][16], b[16][16];
    ushort value=d[i*n+j];
    a[y][x]=d[i*n+p*16+x];
    b[y][x]=d[(p*16+y)*n+j];
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if(phase==0) {
        for(uint k=0;k<16;k++) {
            value=min(value,addsat(a[y][k],a[k][x]));
            threadgroup_barrier(mem_flags::mem_threadgroup);
            a[y][x]=value;
            threadgroup_barrier(mem_flags::mem_threadgroup);
        }
    } else {
        for(uint k=0;k<16;k++) value=min(value,addsat(a[y][k],b[k][x]));
    }
    d[i*n+j]=value;
}
