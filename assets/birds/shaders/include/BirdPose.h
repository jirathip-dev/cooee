#pragma once
#include "Uniforms.h"
#include <metal_stdlib>
using namespace metal;

constant float kTau = 6.2831853;
constant float kLoopHz = 1.5;
constant float kBoundR = 1.05;

struct Pose {
    float hop;
    float sway;
    float lean;
    float crestPerk;
    float wig;
    float wingLift;
    float flap;
    float chirp;
    float2 look;
    float squash;
    float eyeOpen;
    float closure;
    float happy;
    float brow;
    float browRaise;
    float browTilt;
    float browArch;
    float browCock;
    float cross;
};

static inline Pose restingPose(float slow) {
    Pose o;
    o.hop = 0.0;
    o.sway = sin(slow) * 0.025;
    o.lean = 0.0;
    o.crestPerk = 0.0;
    o.wig = 0.0;
    o.wingLift = 0.1;
    o.flap = 0.0;
    o.chirp = 0.0;
    o.look = float2(0.0);
    o.squash = sin(slow) * 0.014;
    o.eyeOpen = 1.0;
    o.closure = 0.0;
    o.happy = 0.0;
    o.brow = 0.0;
    o.browRaise = 0.2;
    o.browTilt = 0.0;
    o.browArch = 0.5;
    o.browCock = 0.0;
    o.cross = 0.0;
    return o;
}

static inline Pose workingPose(Pose o, float ph) {
    float nod = 0.5 + 0.5 * sin(ph * 2.0);
    o.lean = 0.06 + nod * 0.14;
    o.hop = (1.0 - nod) * 0.03;
    o.sway = sin(ph) * 0.04;
    o.crestPerk = 0.03;
    o.wingLift = 0.25 + 0.22 * sin(ph * 2.0);
    o.look = float2(0.12, -0.4);
    o.squash = (1.0 - nod) * 0.02;
    o.eyeOpen = 0.8;
    o.brow = 1.0;
    o.browRaise = 0.196;
    o.browArch = 0.35;
    return o;
}

static inline Pose needsPose(Pose o, float ph) {
    float jump = 0.5 - 0.5 * cos(ph);
    o.hop = jump * 0.08;
    o.sway = sin(ph) * 0.05;
    o.crestPerk = 0.16;
    o.wingLift = 0.75 + 0.35 * sin(ph * 2.0);
    o.flap = 0.35;
    o.chirp = 0.45 + 0.35 * max(0.0, sin(ph));
    o.look = float2(0.0, 0.25);
    o.squash = -jump * 0.04;
    o.eyeOpen = 1.12;
    o.brow = 1.0;
    o.browRaise = 0.226;
    o.browTilt = -0.14;
    o.browArch = 0.8;
    return o;
}

static inline Pose donePose(Pose o, float ph) {
    float b = max(0.0, sin(ph));
    o.hop = b * 0.05;
    o.sway = sin(ph) * 0.05;
    o.crestPerk = 0.08;
    o.wingLift = 0.55 + 0.1 * sin(ph * 2.0);
    o.squash = -b * 0.03;
    o.happy = 1.0;
    o.brow = 0.9;
    o.browRaise = 0.222;
    o.browArch = 1.0;
    return o;
}

static inline Pose failPose(Pose o, float ph) {
    o.hop = -0.02;
    o.lean = 0.16;
    o.sway = 0.13 + sin(ph) * 0.012;
    o.crestPerk = -0.12;
    o.wingLift = -0.12;
    o.look = float2(-0.2, -0.6);
    o.squash = 0.05;
    o.eyeOpen = 0.72;
    o.brow = 1.0;
    o.browRaise = 0.178;
    o.browTilt = -0.30;
    o.browArch = 0.0;
    o.cross = 1.0;
    return o;
}

static inline Pose thinkingPose(Pose o, float ph) {
    o.sway = -0.15 + sin(ph) * 0.07;
    o.lean = -0.06;
    o.hop = (0.5 + 0.5 * sin(ph)) * 0.008;
    o.crestPerk = 0.02 + 0.03 * sin(ph);
    o.wingLift = 0.08;
    o.look = float2(0.85, 0.95);
    o.squash = sin(ph) * 0.012;
    o.brow = 1.0;
    o.browRaise = 0.212;
    o.browArch = 1.0;
    o.browCock = 0.02;
    return o;
}

static inline Pose listeningPose(Pose o, float ph) {
    o.sway = 0.07 + sin(ph * 0.5) * 0.015;
    o.crestPerk = 0.05;
    o.look = float2(0.0, 0.15);
    o.eyeOpen = 1.05;
    o.browRaise = 0.21;
    return o;
}

static inline Pose speakingPose(Pose o, float ph) {
    o.lean = -0.04;
    o.sway = sin(ph) * 0.03;
    o.crestPerk = 0.1;
    o.wingLift = 0.3;
    o.look = float2(0.0, 0.1);
    o.brow = 1.0;
    o.browRaise = 0.205;
    o.browArch = 0.8;
    return o;
}

static inline Pose posePhase(int pose, float time, float seed) {
    float ph = fract(time * kLoopHz + seed * 0.37) * kTau;
    float slow = (time * kLoopHz * 0.25 + seed * 0.37) * kTau;
    Pose o = restingPose(slow);
    switch (pose) {
    case 1:
        return workingPose(o, ph);
    case 2:
        return needsPose(o, ph);
    case 3:
        return donePose(o, ph);
    case 4:
        return failPose(o, ph);
    case 5:
        return thinkingPose(o, ph);
    case 6:
        return listeningPose(o, ph);
    case 7:
        return speakingPose(o, ph);
    default:
        o.sway += 0.05;
        o.eyeOpen = 0.92;
        return o;
    }
}

static inline Pose mixPose(Pose a, Pose b, float k) {
    Pose o;
    o.hop = mix(a.hop, b.hop, k);
    o.sway = mix(a.sway, b.sway, k);
    o.lean = mix(a.lean, b.lean, k);
    o.crestPerk = mix(a.crestPerk, b.crestPerk, k);
    o.wig = mix(a.wig, b.wig, k);
    o.wingLift = mix(a.wingLift, b.wingLift, k);
    o.flap = mix(a.flap, b.flap, k);
    o.chirp = mix(a.chirp, b.chirp, k);
    o.look = mix(a.look, b.look, k);
    o.squash = mix(a.squash, b.squash, k);
    o.eyeOpen = mix(a.eyeOpen, b.eyeOpen, k);
    o.closure = mix(a.closure, b.closure, k);
    o.happy = mix(a.happy, b.happy, k);
    o.brow = mix(a.brow, b.brow, k);
    o.browRaise = mix(a.browRaise, b.browRaise, k);
    o.browTilt = mix(a.browTilt, b.browTilt, k);
    o.browArch = mix(a.browArch, b.browArch, k);
    o.browCock = mix(a.browCock, b.browCock, k);
    o.cross = mix(a.cross, b.cross, k);
    return o;
}

static inline Pose moodPose(Pose o, constant BirdData &b, float time) {
    float drift = clamp(b.mood.x, -1.0, 1.0);
    float s = max(-drift, 0.0), p = max(drift, 0.0), l = clamp(b.mood.w, 0.0, 1.0);
    float shake = sin(time * kTau * 3.0);
    o.eyeOpen = o.eyeOpen * (1.0 - 0.5 * s) + 0.14 * p;
    o.lean += 0.08 * s - 0.06 * l;
    o.crestPerk += 0.16 * p - 0.12 * s + 0.12 * l;
    o.wingLift -= 0.06 * s;
    o.look.y += 0.12 * p - 0.25 * s;
    o.brow = max(o.brow, max(0.7 * s, 0.8 * p));
    o.browRaise = mix(mix(o.browRaise, 0.17, s), 0.228, p);
    o.browTilt *= 1.0 - s;
    o.browArch = mix(mix(o.browArch, 0.2, s), 1.0, p);
    o.squash -= 0.02 * p + b.mood.z * 0.5;
    o.sway += b.mood.y + 0.02 * l * shake;
    o.hop += b.mood.z + 0.02 * l * abs(shake);
    o.chirp = max(o.chirp, l * (0.45 + 0.35 * shake));
    o.happy = max(o.happy, l);
    return o;
}

static inline float restSide(constant BirdData &b) { return (b.motion.z > 0.0) ? -1.0 : 1.0; }

static inline Pose pecked(Pose o, constant BirdData &b, float time) {
    float pw = clamp(b.move.x, 0.0, 1.0);
    float pph = fract(time * kLoopHz) * kTau;
    float peck = pw * pow(0.5 - 0.5 * cos(pph), 2.5);
    o.lean += peck * 0.62;
    o.look.y -= peck * 0.9;
    o.chirp = max(o.chirp, smoothstep(0.55, 1.0, peck) * 0.75);
    o.crestPerk += peck * 0.1 - max(b.move.y, 0.0) * 0.4;
    o.squash += b.move.y + peck * 0.04 + pw * 0.045 * sin(pph - 0.36 * kTau);
    return o;
}

static inline Pose birdPose(constant BirdData &b, float time) {
    float seed = b.bodyAndSeed.w;
    Pose o = posePhase(int(round(b.beakAndPose.w)), time, seed);
    float fromW = clamp(b.feel.y, 0.0, 1.0);
    if (fromW > 0.001) {
        o = mixPose(o, posePhase(int(round(b.feel.x)), time, seed), smoothstep(0.0, 1.0, fromW));
    }
    o.look.x *= restSide(b);
    float poke = b.motion.x, talk = b.motion.y, pet = clamp(b.feel.z, 0.0, 1.0), flutter = clamp(b.feel.w, 0.0, 1.0);
    float ph = fract(time * kLoopHz + seed * 0.37) * kTau;
    o.lean += sin(time * 15.0 + seed) * 0.05 * talk - poke * 0.14 + pet * 0.13;
    o.sway += sin(time * 6.4 + seed) * 0.06 * talk + pet * (0.12 + 0.035 * sin(time * kTau));
    o.hop += abs(sin(time * 10.5 + seed)) * 0.04 * talk + max(poke, 0.0) * 0.025;
    o.crestPerk += poke * 0.3 + talk * 0.18 - pet * 0.12 + flutter * 0.12;
    o.wig = sin(ph) * 0.012 + flutter * sin(ph * 2.0) * 0.055;
    o.wingLift = max(mix(o.wingLift, 0.0, pet * 0.6), max(talk * 0.8, poke * 0.5));
    o.chirp = max(o.chirp, talk * (0.55 + 0.45 * sin(time * 22.0 + seed)));
    o.squash += poke * 0.15 + talk * 0.04 * sin(time * 14.0 + seed) + pet * 0.05;
    o.look = mix(o.look, float2(0.0, -0.2), pet);
    o.happy = max(o.happy, pet);
    o.brow *= 1.0 - pet;
    o.closure = max(max(o.closure, clamp(b.motion.w, 0.0, 1.0)), clamp(poke, 0.0, 1.0) * 0.85);
    return pecked(moodPose(o, b, time), b, time);
}
