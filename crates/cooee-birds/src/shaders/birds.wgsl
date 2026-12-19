// Port of the march/shade half of assets/birds/shaders/Birds.metal.

fn calcNormal(p: vec3<f32>, spin: f32) -> vec3<f32> {
    let e = 0.0015;
    let k = vec2<f32>(1.0, -1.0);
    return normalize(k.xyy * mapBird(p + k.xyy * e, u.time, spin).d +
                     k.yyx * mapBird(p + k.yyx * e, u.time, spin).d +
                     k.yxy * mapBird(p + k.yxy * e, u.time, spin).d +
                     k.xxx * mapBird(p + k.xxx * e, u.time, spin).d);
}

fn calcAO(pos: vec3<f32>, nor: vec3<f32>, spin: f32) -> f32 {
    var occ = 0.0;
    var sca = 1.0;
    for (var i = 0; i < 4; i = i + 1) {
        let h = 0.02 + 0.08 * f32(i);
        occ = occ + (h - mapBird(pos + h * nor, u.time, spin).d) * sca;
        sca = sca * 0.72;
    }
    return clamp(1.0 - 1.35 * occ, 0.3, 1.0);
}

struct March {
    t: f32,
    hit: Hit,
};

fn marchBird(ro: vec3<f32>, rd: vec3<f32>, spin: f32) -> March {
    let scale = max(u.bird.posAndScale.w, 0.01);
    var reach = scale;
    if (u.bird.hatch.x > 0.0) {
        reach = 1.0;
    }
    let oc = ro - (u.bird.posAndScale.xyz + vec3<f32>(0.0, 0.55, 0.0) * scale);
    let bh = dot(oc, rd);
    let disc = bh * bh - (dot(oc, oc) - kBoundR * kBoundR * reach * reach);
    var hit = Hit(1e5, -1, vec3<f32>(0.0));
    if (disc < 0.0) {
        return March(-1.0, hit);
    }
    let tFar = -bh + sqrt(disc);
    var t = max(0.0, -bh - sqrt(disc));
    for (var i = 0; i < 96; i = i + 1) {
        hit = mapBird(ro + rd * t, u.time, spin);
        if (hit.d < 0.0008 * t || t > tFar) {
            break;
        }
        t = t + hit.d;
    }
    if (t > tFar || hit.d > 0.01) {
        return March(-1.0, hit);
    }
    return March(t, hit);
}

fn grained(n: vec3<f32>, hit: Hit, grain: f32) -> vec3<f32> {
    if ((hit.mat != 1 && hit.mat != 2 && hit.mat != 8) || grain <= 0.01) {
        return n;
    }
    let gp = hit.localP * 19.0;
    let g0 = noise3(gp);
    let g = vec3<f32>(noise3(gp + vec3<f32>(0.15, 0.0, 0.0)), noise3(gp + vec3<f32>(0.0, 0.15, 0.0)),
                      noise3(gp + vec3<f32>(0.0, 0.0, 0.15))) - g0;
    return normalize(n + g * 0.042 * grain);
}

fn toned(a: vec3<f32>, mat: i32, dark: bool, mono: bool) -> vec3<f32> {
    let lum = dot(a, vec3<f32>(0.3, 0.6, 0.1));
    if (mat == 3 || mat == 4 || mat == 11) {
        return a;
    }
    if (mono) {
        return vec3<f32>(select(0.04, 0.6, dark) * (0.7 + 0.6 * sqrt(lum)));
    }
    if (dark) {
        return max(mix(vec3<f32>(lum), a, vec3<f32>(1.18)), vec3<f32>(0.0));
    }
    return a;
}

fn shade(pos: vec3<f32>, rd: vec3<f32>, hit: Hit, spin: f32) -> vec3<f32> {
    let dark = u.target_.w > 0.5;
    let n = grained(calcNormal(pos, spin), hit, u.grain * (1.0 - clamp(u.bird.move_.w, 0.0, 1.0)));
    let v = -rd;
    var m = balled(material(hit), hit);
    let mono = u.bird.wingAndFlags.w > 0.5;
    m.albedo = toned(m.albedo, hit.mat, dark, mono);
    let keyDir = normalize(vec3<f32>(0.48, 0.85, 0.72));
    let fillDir = normalize(vec3<f32>(-0.70, 0.42, 0.42));
    let ao = calcAO(pos, n, spin);
    let diffKey = sstep(0.04, 0.98, clamp(dot(n, keyDir) * 0.54 + 0.46, 0.0, 1.0));
    let diffFill = clamp(dot(n, fillDir) * 0.5 + 0.5, 0.0, 1.0);
    let bounce = clamp(-n.y * 0.5 + 0.5, 0.0, 1.0);
    let fresnel = pow(1.0 - max(dot(n, v), 0.0), 3.0);
    let keyTint = select(vec3<f32>(1.36, 1.28, 1.16), vec3<f32>(1.18, 1.10, 1.0), dark);
    let fillTint = select(vec3<f32>(0.46, 0.54, 0.64), vec3<f32>(0.34, 0.42, 0.52), dark);
    let rimTint = select(vec3<f32>(1.12, 1.06, 0.96), vec3<f32>(0.95, 1.0, 1.1), dark);
    var lit = m.albedo * (keyTint * diffKey + fillTint * diffFill * 0.4 + vec3<f32>(0.32, 0.3, 0.26) * bounce * 0.32) * ao;
    lit = lit + mix(m.albedo, rimTint, vec3<f32>(0.45)) * fresnel * select(0.34, 0.75, dark) * ao;
    var s = pow(max(dot(n, normalize(keyDir + v)), 0.0), m.power) * m.spec;
    if (hit.mat == 3) {
        s = s + pow(max(dot(n, normalize(normalize(vec3<f32>(-0.35, 0.65, 0.85)) + v)), 0.0), 180.0) * 0.95;
    }
    lit = lit + vec3<f32>(s) + m.emissive;
    if (u.bird.gaze.z > 0.5 && hit.mat == 1) {
        lit = lit + m.albedo * fresnel * 0.42;
    }
    if (mono) {
        lit = vec3<f32>(dot(lit, vec3<f32>(0.3, 0.6, 0.1)));
    }
    return pow(acesFilm(lit), vec3<f32>(1.0 / 2.2));
}

fn birdAt(p: vec2<f32>, spin: f32) -> vec4<f32> {
    let ro = u.camera.xyz;
    let ww = normalize(u.target_.xyz - ro);
    let uu = normalize(cross(ww, vec3<f32>(0.0, 1.0, 0.0)));
    let vv = cross(uu, ww);
    let rd = normalize(p.x * uu + p.y * vv + u.camera.w * ww);
    let march = marchBird(ro, rd, spin);
    if (march.t < 0.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(shade(ro + rd * march.t, rd, march.hit, spin), 1.0);
}

@fragment
fn birdFragment(vin: VertexOut) -> @location(0) vec4<f32> {
    let res = max(u.resolution, vec2<f32>(1.0));
    let p = (2.0 * vec2<f32>(vin.position.x, res.y - vin.position.y) - res) / res.y;
    let sweep = u.bird.move_.z;
    if (abs(sweep) < 0.05) {
        return birdAt(p, u.bird.gaze.w);
    }
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 5; i = i + 1) {
        acc = acc + birdAt(p, u.bird.gaze.w + sweep * (f32(i) / 4.0 - 0.5));
    }
    return acc / 5.0;
}
