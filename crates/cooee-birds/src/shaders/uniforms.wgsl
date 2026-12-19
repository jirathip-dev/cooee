// Port of assets/birds/shaders/include/Uniforms.h and Fullscreen.metal.

struct EffectUniforms {
    resolution: vec2<f32>,
    time: f32,
    scale: f32,
    colorA: vec4<f32>,
    colorB: vec4<f32>,
    params: vec4<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct BirdData {
    posAndScale: vec4<f32>,
    bodyAndSeed: vec4<f32>,
    crestAndKind: vec4<f32>,
    beakAndPose: vec4<f32>,
    wingAndFlags: vec4<f32>,
    motion: vec4<f32>,
    gaze: vec4<f32>,
    feel: vec4<f32>,
    move_: vec4<f32>,
    mood: vec4<f32>,
    hatch: vec4<f32>,
    shell: vec4<f32>,
};

struct BirdUniforms {
    resolution: vec2<f32>,
    time: f32,
    grain: f32,
    camera: vec4<f32>,
    target_: vec4<f32>,
    bird: BirdData,
};

@vertex
fn fullscreenVertex(@builtin(vertex_index) vid: u32) -> VertexOut {
    var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var out: VertexOut;
    out.position = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = pos[vid] * 0.5 + 0.5;
    return out;
}

// MSL smoothstep evaluates the Hermite formula for any edge order (several call sites pass
// edge0 > edge1); WGSL leaves that case unspecified, so every port goes through this.
fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
