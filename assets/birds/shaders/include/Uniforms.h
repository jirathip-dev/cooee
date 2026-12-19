#pragma once
#include <metal_stdlib>
using namespace metal;

struct EffectUniforms {
    float2 resolution;
    float time;
    float scale;
    float4 colorA;
    float4 colorB;
    float4 params;
};

struct VertexOut {
    float4 position [[position]];
    float2 uv;
};

struct BirdData {
    float4 posAndScale;
    float4 bodyAndSeed;
    float4 crestAndKind;
    float4 beakAndPose;
    float4 wingAndFlags;
    float4 motion;
    float4 gaze;
    float4 feel;
    float4 move;
    float4 mood;
    float4 hatch;
    float4 shell;
};

struct BirdUniforms {
    float2 resolution;
    float time;
    float grain;
    float4 camera;
    float4 target;
    BirdData bird;
};
