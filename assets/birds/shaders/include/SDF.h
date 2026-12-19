#pragma once
#include <metal_stdlib>
using namespace metal;

static inline float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

static inline float smax(float a, float b, float k) { return -smin(-a, -b, k); }

static inline float sdSphere(float3 p, float r) { return length(p) - r; }

static inline float sdCapsule(float3 p, float3 a, float3 b, float r) {
    float3 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - r;
}

static inline float sdEllipsoid(float3 p, float3 r) {
    float k0 = length(p / r);
    float k1 = length(p / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-4);
}

static inline float sdRoundCone(float3 p, float3 a, float3 b, float r1, float r2) {
    float3 ba = b - a;
    float l2 = dot(ba, ba);
    float rr = r1 - r2;
    float a2 = l2 - rr * rr;
    float il2 = 1.0 / l2;
    float3 pa = p - a;
    float y = dot(pa, ba);
    float z = y - l2;
    float3 x2v = pa * l2 - ba * y;
    float x2 = dot(x2v, x2v);
    float y2 = y * y * l2;
    float z2 = z * z * l2;
    float k = sign(rr) * rr * rr * x2;
    if (sign(z) * a2 * z2 > k)
        return sqrt(x2 + z2) * il2 - r2;
    if (sign(y) * a2 * y2 < k)
        return sqrt(x2 + y2) * il2 - r1;
    return (sqrt(x2 * a2 * il2) + y * rr) * il2 - r1;
}

static inline float sdPlume(float3 p, float3 a, float3 mid, float3 tip, float rBase, float rMid, float rTip) {
    float3 q1 = 0.5625 * a + 0.3750 * mid + 0.0625 * tip;
    float3 q2 = 0.2500 * a + 0.5000 * mid + 0.2500 * tip;
    float3 q3 = 0.0625 * a + 0.3750 * mid + 0.5625 * tip;
    float r1 = mix(rBase, rMid, 0.5);
    float r3 = mix(rMid, rTip, 0.5);
    float d = sdRoundCone(p, a, q1, rBase, r1);
    d = min(d, sdRoundCone(p, q1, q2, r1, rMid));
    d = min(d, sdRoundCone(p, q2, q3, rMid, r3));
    return min(d, sdRoundCone(p, q3, tip, r3, rTip));
}

static inline float2 rot2(float2 p, float a) {
    float c = cos(a), s = sin(a);
    return float2(c * p.x - s * p.y, s * p.x + c * p.y);
}

struct Hit {
    float d;
    int mat;
    float3 localP;
};

static inline Hit minHit(Hit a, Hit b) { return (a.d < b.d) ? a : b; }
