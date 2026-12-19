#pragma once
#include <metal_stdlib>
using namespace metal;

static inline float hash31(float3 p) {
    p = fract(p * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

static inline float noise3(float3 x) {
    float3 i = floor(x);
    float3 f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    float nx00 = mix(hash31(i), hash31(i + float3(1, 0, 0)), f.x);
    float nx10 = mix(hash31(i + float3(0, 1, 0)), hash31(i + float3(1, 1, 0)), f.x);
    float nx01 = mix(hash31(i + float3(0, 0, 1)), hash31(i + float3(1, 0, 1)), f.x);
    float nx11 = mix(hash31(i + float3(0, 1, 1)), hash31(i + float3(1, 1, 1)), f.x);
    return mix(mix(nx00, nx10, f.y), mix(nx01, nx11, f.y), f.z);
}
