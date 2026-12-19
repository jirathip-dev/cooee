// Port of assets/birds/shaders/include/Egg.h.

const kEggC: vec3<f32> = vec3<f32>(0.0, 0.5, 0.0);
const kEggR: vec3<f32> = vec3<f32>(0.47, 0.5, 0.47);
const kEggCut: f32 = 0.08;
const kEggMat: i32 = 12;

fn eggCut(q: vec3<f32>) -> f32 {
    let a = atan2(q.x, q.z) * 7.0 / 6.2831853;
    return kEggCut + 0.045 * (abs(fract(a) * 2.0 - 1.0) - 0.5);
}

fn eggShell(q: vec3<f32>) -> f32 {
    let k = 1.0 + 0.16 * clamp(q.y / kEggR.y, -1.0, 1.0);
    let s = vec3<f32>(q.x * k, q.y, q.z * k);
    return (abs(sdEllipsoid(s, kEggR)) - 0.018) * 0.8;
}

fn eggSpace(p: vec3<f32>, hatch: vec4<f32>, sink: f32) -> vec3<f32> {
    var q = p + vec3<f32>(0.0, sink * 0.7, 0.0);
    q = rotXY(q, -hatch.y);
    return q - kEggC;
}

fn lidSpace(q: vec3<f32>, lid: f32) -> vec3<f32> {
    var l = q - vec3<f32>(0.3 * lid, 1.2 * lid, 0.0);
    l.y = l.y - kEggCut;
    l = rotXY(l, lid * 1.4);
    l.y = l.y + kEggCut;
    return l;
}

fn eggHit(p: vec3<f32>) -> Hit {
    let b = u.bird;
    if (b.hatch.x <= 0.0) {
        return Hit(1e5, kEggMat, p);
    }
    let q = eggSpace(p, b.hatch, b.shell.y);
    let low = Hit(smax(eggShell(q), q.y - eggCut(q), 0.004), kEggMat, q);
    let l = lidSpace(q, b.hatch.w);
    let top = Hit(smax(eggShell(l), eggCut(l) - l.y, 0.004), kEggMat, l);
    return minHit(low, top);
}

fn bitShape(bq: vec3<f32>, at: vec3<f32>, fling: f32) -> f32 {
    let dir = normalize(vec3<f32>(at.x, 0.25, at.z));
    let c = at + dir * fling * 0.9 + vec3<f32>(0.0, 0.6 * fling - 1.5 * fling * fling, 0.0);
    var q = bq - c;
    q = rotXY(q, fling * 6.0 + at.x * 10.0);
    return sdEllipsoid(q, vec3<f32>(0.07, 0.022, 0.06) * (1.0 - 0.5 * fling));
}

fn bitsHit(bq: vec3<f32>, scale: f32) -> Hit {
    let b = u.bird;
    let fling = b.shell.x;
    if (b.hatch.x <= 0.0 || b.hatch.w < 0.5 || fling >= 1.0) {
        return Hit(1e5, kEggMat, bq);
    }
    var d = bitShape(bq, vec3<f32>(-0.11, 0.35, 0.08), fling);
    d = min(d, bitShape(bq, vec3<f32>(0.12, 0.33, 0.03), fling));
    d = min(d, bitShape(bq, vec3<f32>(0.02, 0.38, -0.1), fling));
    return Hit(d * scale, kEggMat, bq * 9.0);
}

fn eggAlbedo(q: vec3<f32>, body: vec3<f32>, crest: vec3<f32>, crack: f32) -> vec3<f32> {
    var a = mix(body, vec3<f32>(0.96, 0.93, 0.88), vec3<f32>(0.06));
    let speck = sstep(0.74, 0.82, noise3(q * 38.0));
    a = mix(a, a * mix(vec3<f32>(1.0), crest, vec3<f32>(0.5)) * 0.7, vec3<f32>(speck * 0.45));
    let spread = step(abs(atan2(q.x, q.z)), 3.1416 * crack * 1.05);
    let line = 1.0 - sstep(0.006, 0.016, abs(q.y - eggCut(q)));
    return mix(a, a * 0.22, vec3<f32>(line * spread));
}
