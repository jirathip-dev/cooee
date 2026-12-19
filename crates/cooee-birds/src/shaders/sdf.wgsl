// Port of assets/birds/shaders/include/SDF.h and Noise.h.

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn smax(a: f32, b: f32, k: f32) -> f32 { return -smin(-a, -b, k); }

fn sdSphere(p: vec3<f32>, r: f32) -> f32 { return length(p) - r; }

fn sdCapsule(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - r;
}

fn sdEllipsoid(p: vec3<f32>, r: vec3<f32>) -> f32 {
    let k0 = length(p / r);
    let k1 = length(p / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-4);
}

fn sdRoundCone(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r1: f32, r2: f32) -> f32 {
    let ba = b - a;
    let l2 = dot(ba, ba);
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = dot(pa, ba);
    let z = y - l2;
    let x2v = pa * l2 - ba * y;
    let x2 = dot(x2v, x2v);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = sign(rr) * rr * rr * x2;
    if (sign(z) * a2 * z2 > k) {
        return sqrt(x2 + z2) * il2 - r2;
    }
    if (sign(y) * a2 * y2 < k) {
        return sqrt(x2 + y2) * il2 - r1;
    }
    return (sqrt(x2 * a2 * il2) + y * rr) * il2 - r1;
}

fn sdPlume(p: vec3<f32>, a: vec3<f32>, mid: vec3<f32>, tip: vec3<f32>, rBase: f32, rMid: f32, rTip: f32) -> f32 {
    let q1 = 0.5625 * a + 0.3750 * mid + 0.0625 * tip;
    let q2 = 0.2500 * a + 0.5000 * mid + 0.2500 * tip;
    let q3 = 0.0625 * a + 0.3750 * mid + 0.5625 * tip;
    let r1 = mix(rBase, rMid, 0.5);
    let r3 = mix(rMid, rTip, 0.5);
    var d = sdRoundCone(p, a, q1, rBase, r1);
    d = min(d, sdRoundCone(p, q1, q2, r1, rMid));
    d = min(d, sdRoundCone(p, q2, q3, rMid, r3));
    return min(d, sdRoundCone(p, q3, tip, r3, rTip));
}

fn rot2(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
}

// In-place style helpers for MSL swizzle assignments (`q.xy = rot2(q.xy, a)`).
fn rotXY(q: vec3<f32>, a: f32) -> vec3<f32> {
    let r = rot2(q.xy, a);
    return vec3<f32>(r.x, r.y, q.z);
}

fn rotYZ(q: vec3<f32>, a: f32) -> vec3<f32> {
    let r = rot2(q.yz, a);
    return vec3<f32>(q.x, r.x, r.y);
}

fn rotXZ(q: vec3<f32>, a: f32) -> vec3<f32> {
    let r = rot2(q.xz, a);
    return vec3<f32>(r.x, q.y, r.y);
}

struct Hit {
    d: f32,
    mat: i32,
    localP: vec3<f32>,
};

fn minHit(a: Hit, b: Hit) -> Hit {
    if (a.d < b.d) {
        return a;
    }
    return b;
}

fn hash31(p0: vec3<f32>) -> f32 {
    var p = fract(p0 * 0.1031);
    p = p + dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

fn noise3(x: vec3<f32>) -> f32 {
    let i = floor(x);
    var f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    let nx00 = mix(hash31(i), hash31(i + vec3<f32>(1.0, 0.0, 0.0)), f.x);
    let nx10 = mix(hash31(i + vec3<f32>(0.0, 1.0, 0.0)), hash31(i + vec3<f32>(1.0, 1.0, 0.0)), f.x);
    let nx01 = mix(hash31(i + vec3<f32>(0.0, 0.0, 1.0)), hash31(i + vec3<f32>(1.0, 0.0, 1.0)), f.x);
    let nx11 = mix(hash31(i + vec3<f32>(0.0, 1.0, 1.0)), hash31(i + vec3<f32>(1.0, 1.0, 1.0)), f.x);
    return mix(mix(nx00, nx10, f.y), mix(nx01, nx11, f.y), f.z);
}
