#pragma once
#include "Noise.h"
#include "SDF.h"
#include "Uniforms.h"
#include <metal_stdlib>
using namespace metal;

constant float3 kEggC = float3(0.0, 0.5, 0.0);
constant float3 kEggR = float3(0.47, 0.5, 0.47);
constant float kEggCut = 0.08;
constant int kEggMat = 12;

static inline float eggCut(float3 q) {
    float a = atan2(q.x, q.z) * 7.0 / 6.2831853;
    return kEggCut + 0.045 * (abs(fract(a) * 2.0 - 1.0) - 0.5);
}

static inline float eggShell(float3 q) {
    float3 s = q;
    s.xz *= 1.0 + 0.16 * clamp(q.y / kEggR.y, -1.0, 1.0);
    return (abs(sdEllipsoid(s, kEggR)) - 0.018) * 0.8;
}

static inline float3 eggSpace(float3 p, float4 hatch, float sink) {
    float3 q = p + float3(0.0, sink * 0.7, 0.0);
    q.xy = rot2(q.xy, -hatch.y);
    return q - kEggC;
}

static inline float3 lidSpace(float3 q, float lid) {
    float3 l = q - float3(0.3 * lid, 1.2 * lid, 0.0);
    l.y -= kEggCut;
    l.xy = rot2(l.xy, lid * 1.4);
    l.y += kEggCut;
    return l;
}

static inline Hit eggHit(float3 p, constant BirdData &b) {
    if (b.hatch.x <= 0.0) {
        return Hit{1e5, kEggMat, p};
    }
    float3 q = eggSpace(p, b.hatch, b.shell.y);
    Hit low = Hit{smax(eggShell(q), q.y - eggCut(q), 0.004), kEggMat, q};
    float3 l = lidSpace(q, b.hatch.w);
    Hit top = Hit{smax(eggShell(l), eggCut(l) - l.y, 0.004), kEggMat, l};
    return minHit(low, top);
}

static inline float bitShape(float3 bq, float3 at, float fling) {
    float3 dir = normalize(float3(at.x, 0.25, at.z));
    float3 c = at + dir * fling * 0.9 + float3(0.0, 0.6 * fling - 1.5 * fling * fling, 0.0);
    float3 q = bq - c;
    q.xy = rot2(q.xy, fling * 6.0 + at.x * 10.0);
    return sdEllipsoid(q, float3(0.07, 0.022, 0.06) * (1.0 - 0.5 * fling));
}

static inline Hit bitsHit(float3 bq, constant BirdData &b, float scale) {
    float fling = b.shell.x;
    if (b.hatch.x <= 0.0 || b.hatch.w < 0.5 || fling >= 1.0) {
        return Hit{1e5, kEggMat, bq};
    }
    float d = bitShape(bq, float3(-0.11, 0.35, 0.08), fling);
    d = min(d, bitShape(bq, float3(0.12, 0.33, 0.03), fling));
    d = min(d, bitShape(bq, float3(0.02, 0.38, -0.1), fling));
    return Hit{d * scale, kEggMat, bq * 9.0};
}

static inline float3 eggAlbedo(float3 q, float3 body, float3 crest, float crack) {
    float3 a = mix(body, float3(0.96, 0.93, 0.88), 0.06);
    float speck = smoothstep(0.74, 0.82, noise3(q * 38.0));
    a = mix(a, a * mix(float3(1.0), crest, 0.5) * 0.7, speck * 0.45);
    float spread = step(abs(atan2(q.x, q.z)), 3.1416 * crack * 1.05);
    float line = 1.0 - smoothstep(0.006, 0.016, abs(q.y - eggCut(q)));
    return mix(a, a * 0.22, line * spread);
}
