#include "include/Uniforms.h"

static inline float waveformStrand(float2 p, float t, float audio, float k) {
    float amp = (0.04 + audio * 0.52) * exp(-2.4 * p.x * p.x);
    float freq = 5.0 + k * 2.6;
    float spd = (2.8 + audio * 5.6) * (k == 1.0 ? -1.0 : 1.0);
    float y = sin(p.x * freq + t * spd + k * 1.9) * amp * (1.0 - k * 0.22) +
              sin(p.x * (freq * 1.7) - t * spd * 1.3) * amp * 0.30;
    return abs(p.y - y);
}

fragment half4 waveformFragment(VertexOut in [[stage_in]], constant EffectUniforms &u [[buffer(0)]]) {
    float2 p = (in.uv - 0.5) * 2.0;
    float audio = clamp(u.params.z, 0.0, 1.0);
    bool isDark = u.params.w > 0.5;
    float3 accum = float3(0.0);
    float alpha = 0.0;
    for (int i = 0; i < 3; ++i) {
        float k = float(i);
        float dy = waveformStrand(p, u.time, audio, k);
        float core = exp(-dy * 24.0);
        float glow = exp(-dy * 6.5) * (0.28 + audio * 0.42);
        float3 tint = mix(u.colorA.rgb, u.colorB.rgb, k * 0.5);
        float3 accent = isDark ? min(tint * 1.35 + 0.12, float3(1.0)) : mix(tint, float3(0.20, 0.14, 0.10), 0.18);
        float energy = (core * 0.85 + glow * 0.42) * smoothstep(1.0, 0.45, abs(p.x));
        accum += accent * energy;
        alpha = max(alpha, clamp(energy * 1.15, 0.0, 1.0));
    }
    return half4(half3(clamp(accum, 0.0, 1.0) * alpha), half(alpha));
}
