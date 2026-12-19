#pragma once
#include "BirdPose.h"
#include "SDF.h"
#include <metal_stdlib>
using namespace metal;

static inline float browArc(float3 p, float arch) {
    float3 m = float3(0.0, 0.012 * arch, 0.0);
    return min(sdCapsule(p, float3(-0.031, 0.0, 0.0), m, 0.0095), sdCapsule(p, m, float3(0.031, 0.0, 0.0), 0.0095));
}

static inline float shell(float3 bq, float inflate) { return sdEllipsoid(bq, float3(0.385, 0.365, 0.372) + inflate); }

static inline float galahCrest(float3 bq, float perk, float wig) {
    float cap = sdEllipsoid(bq - float3(0.0, 0.012, -0.006), float3(0.39, 0.37, 0.378));
    float hairline = -(bq.y - 0.215 + 0.045 * cos(bq.x * 4.0) - 0.06 * bq.z);
    float d = smax(cap, hairline, 0.06);
    float3 tq = bq - float3(wig, 0.31 + perk * 0.05, -0.03);
    tq.yz = rot2(tq.yz, 0.55 + perk * 0.5);
    float tuft = sdEllipsoid(tq, float3(0.11, 0.08 + perk * 0.05, 0.17));
    return smin(d, tuft, 0.09);
}

static inline float cockatooCrest(float3 bq, float perk, float wig) {
    float p = perk * 0.35;
    float d = 1e5;
    for (int i = 0; i < 4; ++i) {
        float s = float(i) - 1.5;
        float x = s * 0.075;
        float zb = 0.08 - abs(s) * 0.05;
        float h = 0.53 - abs(s) * 0.04 + p * (1.0 - abs(s) * 0.2);
        d = min(d, sdPlume(bq, float3(x * 0.4, 0.30, zb), float3(x * 0.9 + wig, h - 0.02, zb - 0.02),
                           float3(x * 1.5 + wig * 1.4, h + 0.04, zb + 0.09), 0.048 - abs(s) * 0.004,
                           0.036 - abs(s) * 0.003, 0.016));
    }
    return d;
}

static inline float budgieCrest(float3 bq, float perk, float wig) {
    float region = max(-(bq.z - 0.06 - 0.12 * bq.y), -(bq.y + 0.03 - 0.25 * bq.z));
    float face = smax(shell(bq, 0.01), region, 0.03);
    float tuft = sdPlume(bq, float3(0.0, 0.33, 0.10), float3(0.0, 0.42 + perk * 0.2, 0.12),
                         float3(0.0 + wig, 0.45 + perk * 0.25, 0.06), 0.045, 0.03, 0.012);
    return smin(face, tuft, 0.03);
}

static inline float wrenCrest(float3 bq, float perk) {
    float cap = sdEllipsoid(bq - float3(0.0, 0.016, -0.004), float3(0.388, 0.368, 0.376));
    float d = smax(cap, -(bq.y - 0.17 + 0.04 * cos(bq.x * 3.8)), 0.024);
    float3 ep = float3(abs(bq.x), bq.y, bq.z);
    float ear = smax(shell(bq, 0.012), sdSphere(ep - float3(0.29, 0.04, 0.17), 0.075), 0.02);
    float tail = sdPlume(bq, float3(0.0, -0.04, -0.31), float3(0.0, 0.14, -0.56),
                         float3(0.03, 0.44 + perk * 0.3, -0.72), 0.09, 0.085, 0.06);
    return min(min(d, ear), tail);
}

static inline float kookaburraCrest(float3 bq, float perk, float wig) {
    float t1 = sdCapsule(bq, float3(0.0, 0.32, 0.02), float3(0.01 + wig, 0.44 + perk * 0.2, -0.06), 0.06);
    float t2 = sdCapsule(bq, float3(-0.06, 0.31, -0.03), float3(-0.10 - wig, 0.41 + perk * 0.2, -0.10), 0.05);
    float t3 = sdCapsule(bq, float3(0.06, 0.31, -0.03), float3(0.10 + wig, 0.41 + perk * 0.2, -0.10), 0.05);
    return smin(t1, min(t2, t3), 0.04);
}

static inline float crestShape(int kind, float3 bq, float perk, float wig) {
    switch (kind) {
    case 0:
        return galahCrest(bq, perk, wig);
    case 1:
        return cockatooCrest(bq, perk, wig);
    case 2:
        return budgieCrest(bq, perk, wig);
    case 3:
        return wrenCrest(bq, perk);
    default:
        return kookaburraCrest(bq, perk, wig);
    }
}

static inline Hit beakShape(int kind, float3 bq, float chirp) {
    float up = chirp * 0.022;
    float drop = chirp * 0.055;
    if (kind == 3) {
        float u = sdRoundCone(bq, float3(0.0, 0.0, 0.34), float3(0.0, -0.005 + up, 0.47), 0.032, 0.006);
        float l = sdRoundCone(bq, float3(0.0, -0.02, 0.34), float3(0.0, -0.03 - drop, 0.44), 0.026, 0.006);
        return Hit{min(u, l), 5, bq};
    }
    if (kind == 4) {
        float u = sdRoundCone(bq, float3(0.0, 0.01, 0.31), float3(0.0, -0.025 + up, 0.60), 0.065, 0.016);
        float l = sdRoundCone(bq, float3(0.0, -0.045, 0.31), float3(0.0, -0.05 - drop, 0.56), 0.05, 0.014);
        return minHit(Hit{u, 5, bq}, Hit{l, 10, bq});
    }
    float size = (kind == 1) ? 1.18 : ((kind == 2) ? 0.92 : 1.0);
    float3 b = bq / size;
    float u = sdPlume(b, float3(0.0, -0.005, 0.335), float3(0.0, -0.005 + up, 0.44), float3(0.0, -0.07 + up, 0.475),
                      0.058, 0.04, 0.010);
    float l = sdRoundCone(b, float3(0.0, -0.04, 0.335), float3(0.0, -0.06 - drop, 0.41), 0.044, 0.014);
    return Hit{min(u, l) * size, 5, bq};
}

static inline float wingShape(float3 bq, float lift, float flap) {
    float3 wp = float3(abs(bq.x), bq.y, bq.z) - float3(0.28, 0.07, -0.03);
    wp.xy = rot2(wp.xy, lift + flap);
    wp.yz = rot2(wp.yz, -0.3);
    return sdEllipsoid(wp - float3(0.05, -0.13, 0.0), float3(0.07, 0.19, 0.22));
}

static inline float eyesShape(float3 bq, Pose o, float2 eyeShift) {
    float3 eyeL = bq - float3(-0.09 + eyeShift.x, 0.07 + eyeShift.y, 0.345);
    float3 eyeR = bq - float3(0.09 + eyeShift.x, 0.07 + eyeShift.y, 0.345);
    float closure = max(o.closure, saturate(o.happy * 2.0) * 0.9);
    float halfH = mix(0.048 * o.eyeOpen, 0.004, closure);
    if (o.cross > 0.5) {
        float3 a = float3(-0.03, -0.03, 0.0), c = float3(0.03, 0.03, 0.0), f = float3(1.0, -1.0, 1.0);
        return min(min(sdCapsule(eyeL, a, c, 0.012), sdCapsule(eyeL, a * f, c * f, 0.012)),
                   min(sdCapsule(eyeR, a, c, 0.012), sdCapsule(eyeR, a * f, c * f, 0.012)));
    }
    if (o.happy > 0.5) {
        float3 a = float3(-0.036, -0.014, 0.0), m = float3(0.0, 0.02, 0.012), e = float3(0.036, -0.014, 0.0);
        return min(min(sdCapsule(eyeL, a, m, 0.015), sdCapsule(eyeL, m, e, 0.015)),
                   min(sdCapsule(eyeR, a, m, 0.015), sdCapsule(eyeR, m, e, 0.015)));
    }
    return min(sdCapsule(eyeL, float3(0.0, -halfH, 0.0), float3(0.0, halfH, 0.0), 0.03),
               sdCapsule(eyeR, float3(0.0, -halfH, 0.0), float3(0.0, halfH, 0.0), 0.03));
}

static inline float browsShape(float3 bq, Pose o, float2 eyeShift) {
    if (o.brow <= 0.02) {
        return 1e5;
    }
    float3 bL = bq - float3(-0.092 + eyeShift.x * 0.5, o.browRaise + o.browCock, 0.34);
    float3 bR = bq - float3(0.092 + eyeShift.x * 0.5, o.browRaise, 0.34);
    bL.xy = rot2(bL.xy, o.browTilt - o.browCock * 6.0);
    bR.xy = rot2(bR.xy, -o.browTilt);
    return min(browArc(bL, o.browArch), browArc(bR, o.browArch)) + (1.0 - o.brow) * 0.012;
}
