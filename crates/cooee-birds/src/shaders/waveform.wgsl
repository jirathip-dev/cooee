// Port of assets/birds/shaders/Waveform.metal.

@group(0) @binding(0) var<uniform> e: EffectUniforms;

fn waveformStrand(p: vec2<f32>, t: f32, audio: f32, k: f32) -> f32 {
    let amp = (0.04 + audio * 0.52) * exp(-2.4 * p.x * p.x);
    let freq = 5.0 + k * 2.6;
    let spd = (2.8 + audio * 5.6) * select(1.0, -1.0, k == 1.0);
    let y = sin(p.x * freq + t * spd + k * 1.9) * amp * (1.0 - k * 0.22) +
            sin(p.x * (freq * 1.7) - t * spd * 1.3) * amp * 0.30;
    return abs(p.y - y);
}

@fragment
fn waveformFragment(vin: VertexOut) -> @location(0) vec4<f32> {
    let p = (vin.uv - 0.5) * 2.0;
    let audio = clamp(e.params.z, 0.0, 1.0);
    let isDark = e.params.w > 0.5;
    var accum = vec3<f32>(0.0);
    var alpha = 0.0;
    for (var i = 0; i < 3; i = i + 1) {
        let k = f32(i);
        let dy = waveformStrand(p, e.time, audio, k);
        let core = exp(-dy * 24.0);
        let glow = exp(-dy * 6.5) * (0.28 + audio * 0.42);
        let tint = mix(e.colorA.rgb, e.colorB.rgb, vec3<f32>(k * 0.5));
        let accent = select(mix(tint, vec3<f32>(0.20, 0.14, 0.10), vec3<f32>(0.18)),
                            min(tint * 1.35 + 0.12, vec3<f32>(1.0)), isDark);
        let energy = (core * 0.85 + glow * 0.42) * sstep(1.0, 0.45, abs(p.x));
        accum = accum + accent * energy;
        alpha = max(alpha, clamp(energy * 1.15, 0.0, 1.0));
    }
    return vec4<f32>(clamp(accum, vec3<f32>(0.0), vec3<f32>(1.0)) * alpha, alpha);
}
