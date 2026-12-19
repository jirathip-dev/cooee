// Port of the material half of assets/birds/shaders/Birds.metal.

@group(0) @binding(0) var<uniform> u: BirdUniforms;

struct Material {
    albedo: vec3<f32>,
    spec: f32,
    power: f32,
    emissive: vec3<f32>,
};

fn toLinear(c: vec3<f32>) -> vec3<f32> { return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2)); }

fn acesFilm(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn kookaMask(lp: vec3<f32>) -> f32 {
    let sp = vec3<f32>(abs(lp.x), lp.y, lp.z);
    let back = clamp((0.30 - sp.z) / 0.42, 0.0, 1.0);
    let half_ = mix(0.026, 0.007, back);
    let centre = 0.07 - 0.02 * back;
    let across = 1.0 - sstep(half_ - 0.004, half_ + 0.012, abs(sp.y - centre));
    let start = sstep(0.145, 0.175, sp.x);
    let end = sstep(-0.14, -0.04, sp.z);
    return across * start * end;
}

fn bodyAlbedo(lp: vec3<f32>, kind: i32) -> vec3<f32> {
    let b = u.bird;
    let body = toLinear(b.bodyAndSeed.rgb);
    let lum = dot(body, vec3<f32>(0.3, 0.6, 0.1));
    let open = 1.0 - clamp(b.move_.w, 0.0, 1.0);
    let faced = sstep(0.5, 1.0, open);
    let belly = sstep(0.26, 0.05, length(lp - vec3<f32>(0.0, -0.13, 0.28))) * sstep(0.2, 0.8, open);
    var a = mix(body, mix(body, vec3<f32>(0.95, 0.9, 0.8), vec3<f32>(0.3)), vec3<f32>(belly * sstep(0.03, 0.25, lum)));
    var blushAmt = 0.16;
    if (kind == 0) {
        blushAmt = 0.32;
    } else if (kind == 2 || kind == 1) {
        blushAmt = 0.0;
    }
    blushAmt = min(blushAmt + clamp(b.feel.z, 0.0, 1.0) * 0.22, 0.5);
    var blushCol = vec3<f32>(0.94, 0.30, 0.28);
    if (kind == 0) {
        blushCol = vec3<f32>(0.86, 0.16, 0.24);
    }
    let cheeks = sstep(0.09, 0.015, length(vec3<f32>(abs(lp.x), lp.y, lp.z) - vec3<f32>(0.17, 0.0, 0.3)));
    a = mix(a, blushCol, vec3<f32>(cheeks * blushAmt * faced));
    if (kind == 4) {
        a = mix(a, toLinear(b.crestAndKind.rgb), vec3<f32>(kookaMask(lp) * 0.92 * faced));
    }
    return a;
}

fn wingAlbedo(lp: vec3<f32>, kind: i32) -> vec3<f32> {
    let b = u.bird;
    let wing = toLinear(b.wingAndFlags.rgb);
    if (kind == 2) {
        let bars = sstep(0.35, 0.65, 0.5 + 0.5 * sin(lp.y * 70.0 + lp.z * 20.0));
        return mix(wing, wing * 0.25, vec3<f32>(bars * 0.7));
    }
    if (kind == 3) {
        return mix(wing, toLinear(b.bodyAndSeed.rgb), vec3<f32>(0.5));
    }
    return wing;
}

fn ballSwirl(base: vec3<f32>, lp: vec3<f32>, ball: f32) -> vec3<f32> {
    let b = u.bird;
    let s = (lp - kBallC) / kBallR;
    let band = sin(atan2(s.x, s.z) + s.y * (4.2 + (1.0 - ball) * 3.0));
    let edge = mix(0.75, -1.2, sstep(0.0, 0.85, ball));
    let keep = sstep(edge - 0.12, edge + 0.04, s.y) * sstep(0.0, 0.15, ball);
    let swirl = sstep(0.42, 0.62, band) * keep;
    let rim = (sstep(0.30, 0.42, band) * keep - swirl) * ball;
    let crest = toLinear(b.crestAndKind.rgb);
    let a = mix(base, crest, vec3<f32>(swirl));
    return mix(a, mix(toLinear(b.bodyAndSeed.rgb), crest, vec3<f32>(0.5)) * 1.06, vec3<f32>(rim * 0.6));
}

fn balled(m: Material, hit: Hit) -> Material {
    let k = clamp(u.bird.move_.w, 0.0, 1.0);
    if (k <= 0.0 || (hit.mat != 1 && hit.mat != 2 && hit.mat != 8)) {
        return m;
    }
    return Material(ballSwirl(m.albedo, hit.localP, k), mix(m.spec, 0.2, k), mix(m.power, 34.0, k), m.emissive);
}

fn material(hit: Hit) -> Material {
    let b = u.bird;
    let kind = i32(round(b.crestAndKind.w));
    let beak = toLinear(b.beakAndPose.rgb);
    let ink = vec3<f32>(0.045, 0.028, 0.032);
    let lum = dot(toLinear(b.bodyAndSeed.rgb), vec3<f32>(0.3, 0.6, 0.1));
    let none = vec3<f32>(0.0);
    switch (hit.mat) {
        case 1: { return Material(bodyAlbedo(hit.localP, kind), 0.08, 18.0, none); }
        case 8: { return Material(wingAlbedo(hit.localP, kind), 0.06, 18.0, none); }
        case 2: { return Material(toLinear(b.crestAndKind.rgb), 0.12, 24.0, none); }
        case 3: { return Material(vec3<f32>(0.012, 0.011, 0.015), 1.45, 120.0, none); }
        case 11: {
            return Material(mix(ink, vec3<f32>(0.2, 0.17, 0.16), vec3<f32>(1.0 - sstep(0.04, 0.09, lum))), 0.04, 18.0, none);
        }
        case 5: { return Material(beak, 0.24, 36.0, none); }
        case 10: { return Material(mix(beak, vec3<f32>(0.8, 0.74, 0.62), vec3<f32>(0.75)), 0.24, 36.0, none); }
        case 6: { return Material(mix(beak * 0.5, vec3<f32>(0.3, 0.24, 0.22), vec3<f32>(0.55)), 0.05, 18.0, none); }
        case 12: {
            let albedo = eggAlbedo(hit.localP, toLinear(b.bodyAndSeed.rgb), toLinear(b.crestAndKind.rgb), b.hatch.z);
            return Material(albedo, 0.16, 28.0, none);
        }
        default: { return Material(ink, 0.04, 18.0, none); }
    }
}
