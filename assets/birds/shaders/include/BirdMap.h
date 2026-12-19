#pragma once
#include "BirdShape.h"
#include "Egg.h"
#include <metal_stdlib>
using namespace metal;

constant float3 kBallC = float3(0.0, 0.05, 0.0);
constant float kBallR = 0.42;
constant float3 kCrestBase = float3(0.0, 0.30, 0.04);

struct BirdSpace {
    float3 bq;
    float3 feet;
    float2 look;
};

static inline BirdSpace birdSpace(float3 p, Pose o, constant BirdData &b, float spin) {
    float2 look = clamp(b.gaze.xy + o.look, float2(-1.2), float2(1.2));
    float yaw = clamp(b.motion.z + look.x * 0.35, -0.9, 0.9);
    float3 qFeet = p;
    qFeet.xz = rot2(qFeet.xz, yaw * 0.65 + spin);
    float3 q = p;
    q.y -= o.hop;
    float sx = 1.0 + o.squash;
    q.xz /= sx;
    q.y *= max(sx, 0.74);
    q.y -= 0.12;
    q.xy = rot2(q.xy, o.sway);
    q.yz = rot2(q.yz, o.lean - look.y * 0.12);
    q.xz = rot2(q.xz, yaw + spin);
    q.y += 0.12;
    return BirdSpace{q - float3(0.0, 0.43, 0.0), qFeet, look};
}

static inline Hit hullShape(float3 bq, int kind, Pose o, float flap, float ball) {
    float limbs = 1.0 - smoothstep(0.0, 0.6, 1.0 - ball);
    float tailLen = (kind == 3) ? 0.0 : 1.0;
    float dTorso = sdEllipsoid(bq - kBallC * ball, mix(float3(0.385, 0.365, 0.372), float3(kBallR), ball));
    float dTail = sdRoundCone(bq, float3(0.0, -0.10, -0.30), float3(0.0, -0.06, -0.30 - 0.17 * tailLen), 0.10, 0.04) +
                  limbs * 0.16;
    float dBody = smin(dTorso, dTail, 0.06);
    float dWing = wingShape(bq, o.wingLift, flap) + limbs * 0.12;
    float dBack =
        smax(sdEllipsoid(bq - float3(0.0, 0.02, -0.03), float3(0.39, 0.37, 0.375)), bq.z + 0.17 - 0.1 * bq.y, 0.05);
    float dWingAll = (kind == 0 || kind == 4) ? min(dWing, dBack) : dWing;
    return Hit{smin(dBody, dWing, 0.04), (dWingAll < dBody - 0.004) ? 8 : 1, bq};
}

static inline float morphedCrest(int kind, float3 bq, Pose o, float ball) {
    float grown = smoothstep(0.25, 0.85, 1.0 - ball);
    float cs = mix(0.3, 1.0, grown);
    float3 cq = bq - kCrestBase;
    cq.xz = rot2(cq.xz, (1.0 - grown) * 2.4);
    return crestShape(kind, kCrestBase + cq / cs, o.crestPerk, o.wig) * cs + (1.0 - grown) * 0.05;
}

static inline Hit mapBird(float3 worldP, constant BirdData &b, float time, float spin) {
    float scale = max(b.posAndScale.w, 0.01);
    float3 p = (worldP - b.posAndScale.xyz) / scale;
    int kind = int(round(b.crestAndKind.w));
    float seed = b.bodyAndSeed.w;
    float ball = clamp(b.move.w, 0.0, 1.0);
    float limbs = 1.0 - smoothstep(0.0, 0.6, 1.0 - ball);
    float face = 1.0 - smoothstep(0.5, 1.0, 1.0 - ball);
    Pose o = birdPose(b, time);
    BirdSpace s = birdSpace(p, o, b, spin);
    float3 bq = s.bq;
    float ph = fract(time * kLoopHz + seed * 0.37) * kTau;
    Hit h = hullShape(bq, kind, o, sin(ph * 2.0) * o.flap, ball);
    h.d *= scale;
    float3 fq = float3(abs(s.feet.x), s.feet.y - o.hop * 0.45, s.feet.z);
    float dFeet = sdEllipsoid(fq - float3(0.11, 0.05, 0.05), float3(0.07, 0.04, 0.09)) + limbs * 0.1;
    float2 eyeShift = float2(clamp(s.look.x * 0.026, -0.03, 0.03), clamp(s.look.y * 0.022, -0.022, 0.022));
    Hit beak = beakShape(kind, bq, o.chirp);
    float dMouth = (o.chirp > 0.12) ? sdEllipsoid(bq - float3(0.0, -0.04 - o.chirp * 0.02, 0.375),
                                                  float3(0.03, 0.02 + o.chirp * 0.025, 0.03))
                                    : 1e5;
    float sunk = face * 0.07;
    h = minHit(h, Hit{morphedCrest(kind, bq, o, ball) * scale, 2, bq});
    h = minHit(h, Hit{(eyesShape(bq, o, eyeShift) + sunk) * scale, 3, bq});
    h = minHit(h, Hit{(dMouth + sunk) * scale, 4, bq});
    h = minHit(h, Hit{(browsShape(bq, o, eyeShift) + sunk) * scale, 11, bq});
    h = minHit(h, Hit{(beak.d + face * 0.14) * scale, beak.mat, bq});
    h = minHit(h, Hit{dFeet * scale, 6, s.feet});
    h = minHit(h, bitsHit(bq, b, scale));
    return minHit(h, eggHit(worldP, b));
}
