#include "include/BirdMap.h"
#include "include/Noise.h"

struct Material {
    float3 albedo;
    float spec;
    float power;
    float3 emissive;
};

static inline float3 calcNormal(float3 p, constant BirdUniforms &u, float spin) {
    const float e = 0.0015;
    float2 k = float2(1.0, -1.0);
    return normalize(k.xyy * mapBird(p + k.xyy * e, u.bird, u.time, spin).d +
                     k.yyx * mapBird(p + k.yyx * e, u.bird, u.time, spin).d +
                     k.yxy * mapBird(p + k.yxy * e, u.bird, u.time, spin).d +
                     k.xxx * mapBird(p + k.xxx * e, u.bird, u.time, spin).d);
}

static inline float calcAO(float3 pos, float3 nor, constant BirdUniforms &u, float spin) {
    float occ = 0.0;
    float sca = 1.0;
    for (int i = 0; i < 4; ++i) {
        float h = 0.02 + 0.08 * float(i);
        occ += (h - mapBird(pos + h * nor, u.bird, u.time, spin).d) * sca;
        sca *= 0.72;
    }
    return clamp(1.0 - 1.35 * occ, 0.3, 1.0);
}

static inline float3 toLinear(float3 c) { return pow(max(c, float3(0.0)), float3(2.2)); }

static inline float3 acesFilm(float3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

static inline float kookaMask(float3 lp) {
    float3 sp = float3(abs(lp.x), lp.y, lp.z);
    float back = clamp((0.30 - sp.z) / 0.42, 0.0, 1.0);
    float half_ = mix(0.026, 0.007, back);
    float centre = 0.07 - 0.02 * back;
    float across = 1.0 - smoothstep(half_ - 0.004, half_ + 0.012, abs(sp.y - centre));
    float start = smoothstep(0.145, 0.175, sp.x);
    float end = smoothstep(-0.14, -0.04, sp.z);
    return across * start * end;
}

static inline float3 bodyAlbedo(float3 lp, int kind, constant BirdData &b) {
    float3 body = toLinear(b.bodyAndSeed.rgb);
    float lum = dot(body, float3(0.3, 0.6, 0.1));
    float open = 1.0 - clamp(b.move.w, 0.0, 1.0);
    float faced = smoothstep(0.5, 1.0, open);
    float belly = smoothstep(0.26, 0.05, length(lp - float3(0.0, -0.13, 0.28))) * smoothstep(0.2, 0.8, open);
    float3 a = mix(body, mix(body, float3(0.95, 0.9, 0.8), 0.3), belly * smoothstep(0.03, 0.25, lum));
    float blushAmt = (kind == 0) ? 0.32 : ((kind == 2) ? 0.0 : ((kind == 1) ? 0.0 : 0.16));
    blushAmt = min(blushAmt + clamp(b.feel.z, 0.0, 1.0) * 0.22, 0.5);
    float3 blushCol = (kind == 0) ? float3(0.86, 0.16, 0.24) : float3(0.94, 0.30, 0.28);
    float cheeks = smoothstep(0.09, 0.015, length(float3(abs(lp.x), lp.y, lp.z) - float3(0.17, 0.0, 0.3)));
    a = mix(a, blushCol, cheeks * blushAmt * faced);
    if (kind == 4) {
        a = mix(a, toLinear(b.crestAndKind.rgb), kookaMask(lp) * 0.92 * faced);
    }
    return a;
}

static inline float3 wingAlbedo(float3 lp, int kind, constant BirdData &b) {
    float3 wing = toLinear(b.wingAndFlags.rgb);
    if (kind == 2) {
        float bars = smoothstep(0.35, 0.65, 0.5 + 0.5 * sin(lp.y * 70.0 + lp.z * 20.0));
        return mix(wing, wing * 0.25, bars * 0.7);
    }
    if (kind == 3) {
        return mix(wing, toLinear(b.bodyAndSeed.rgb), 0.5);
    }
    return wing;
}

static inline float3 ballSwirl(float3 base, float3 lp, constant BirdData &b, float ball) {
    float3 s = (lp - kBallC) / kBallR;
    float band = sin(atan2(s.x, s.z) + s.y * (4.2 + (1.0 - ball) * 3.0));
    float edge = mix(0.75, -1.2, smoothstep(0.0, 0.85, ball));
    float keep = smoothstep(edge - 0.12, edge + 0.04, s.y) * smoothstep(0.0, 0.15, ball);
    float swirl = smoothstep(0.42, 0.62, band) * keep;
    float rim = (smoothstep(0.30, 0.42, band) * keep - swirl) * ball;
    float3 crest = toLinear(b.crestAndKind.rgb);
    float3 a = mix(base, crest, swirl);
    return mix(a, mix(toLinear(b.bodyAndSeed.rgb), crest, 0.5) * 1.06, rim * 0.6);
}

static inline Material balled(Material m, Hit hit, constant BirdData &b) {
    float k = clamp(b.move.w, 0.0, 1.0);
    if (k <= 0.0 || (hit.mat != 1 && hit.mat != 2 && hit.mat != 8)) {
        return m;
    }
    return Material{ballSwirl(m.albedo, hit.localP, b, k), mix(m.spec, 0.2, k), mix(m.power, 34.0, k), m.emissive};
}

static inline Material material(Hit hit, constant BirdData &b) {
    int kind = int(round(b.crestAndKind.w));
    float3 beak = toLinear(b.beakAndPose.rgb);
    float3 ink = float3(0.045, 0.028, 0.032);
    float lum = dot(toLinear(b.bodyAndSeed.rgb), float3(0.3, 0.6, 0.1));
    switch (hit.mat) {
    case 1:
        return Material{bodyAlbedo(hit.localP, kind, b), 0.08, 18.0, float3(0.0)};
    case 8:
        return Material{wingAlbedo(hit.localP, kind, b), 0.06, 18.0, float3(0.0)};
    case 2:
        return Material{toLinear(b.crestAndKind.rgb), 0.12, 24.0, float3(0.0)};
    case 3:
        return Material{float3(0.012, 0.011, 0.015), 1.45, 120.0, float3(0.0)};
    case 11:
        return Material{mix(ink, float3(0.2, 0.17, 0.16), 1.0 - smoothstep(0.04, 0.09, lum)), 0.04, 18.0, float3(0.0)};
    case 5:
        return Material{beak, 0.24, 36.0, float3(0.0)};
    case 10:
        return Material{mix(beak, float3(0.8, 0.74, 0.62), 0.75), 0.24, 36.0, float3(0.0)};
    case 6:
        return Material{mix(beak * 0.5, float3(0.3, 0.24, 0.22), 0.55), 0.05, 18.0, float3(0.0)};
    case kEggMat:
        return Material{eggAlbedo(hit.localP, toLinear(b.bodyAndSeed.rgb), toLinear(b.crestAndKind.rgb), b.hatch.z),
                        0.16, 28.0, float3(0.0)};
    default:
        return Material{ink, 0.04, 18.0, float3(0.0)};
    }
}

static inline float marchBird(float3 ro, float3 rd, constant BirdUniforms &u, float spin, thread Hit &hit) {
    float scale = max(u.bird.posAndScale.w, 0.01);
    float reach = (u.bird.hatch.x > 0.0) ? 1.0 : scale;
    float3 oc = ro - (u.bird.posAndScale.xyz + float3(0.0, 0.55, 0.0) * scale);
    float bh = dot(oc, rd);
    float disc = bh * bh - (dot(oc, oc) - kBoundR * kBoundR * reach * reach);
    if (disc < 0.0) {
        return -1.0;
    }
    float tFar = -bh + sqrt(disc);
    float t = max(0.0, -bh - sqrt(disc));
    hit = Hit{1e5, -1, float3(0.0)};
    for (int i = 0; i < 96; ++i) {
        hit = mapBird(ro + rd * t, u.bird, u.time, spin);
        if (hit.d < 0.0008 * t || t > tFar)
            break;
        t += hit.d;
    }
    return (t > tFar || hit.d > 0.01) ? -1.0 : t;
}

static inline float3 grained(float3 n, Hit hit, float grain) {
    if ((hit.mat != 1 && hit.mat != 2 && hit.mat != 8) || grain <= 0.01) {
        return n;
    }
    float3 gp = hit.localP * 19.0;
    float g0 = noise3(gp);
    float3 g =
        float3(noise3(gp + float3(0.15, 0, 0)), noise3(gp + float3(0, 0.15, 0)), noise3(gp + float3(0, 0, 0.15))) - g0;
    return normalize(n + g * 0.042 * grain);
}

static inline float3 toned(float3 a, int mat, bool dark, bool mono) {
    float lum = dot(a, float3(0.3, 0.6, 0.1));
    if (mat == 3 || mat == 4 || mat == 11) {
        return a;
    }
    if (mono) {
        return float3((dark ? 0.6 : 0.04) * (0.7 + 0.6 * sqrt(lum)));
    }
    return dark ? max(mix(float3(lum), a, 1.18), float3(0.0)) : a;
}

static inline float3 shade(float3 pos, float3 rd, Hit hit, constant BirdUniforms &u, float spin) {
    bool dark = u.target.w > 0.5;
    float3 n = grained(calcNormal(pos, u, spin), hit, u.grain * (1.0 - clamp(u.bird.move.w, 0.0, 1.0)));
    float3 v = -rd;
    Material m = balled(material(hit, u.bird), hit, u.bird);
    bool mono = u.bird.wingAndFlags.w > 0.5;
    m.albedo = toned(m.albedo, hit.mat, dark, mono);
    float3 keyDir = normalize(float3(0.48, 0.85, 0.72));
    float3 fillDir = normalize(float3(-0.70, 0.42, 0.42));
    float ao = calcAO(pos, n, u, spin);
    float diffKey = smoothstep(0.04, 0.98, clamp(dot(n, keyDir) * 0.54 + 0.46, 0.0, 1.0));
    float diffFill = clamp(dot(n, fillDir) * 0.5 + 0.5, 0.0, 1.0);
    float bounce = clamp(-n.y * 0.5 + 0.5, 0.0, 1.0);
    float fresnel = pow(1.0 - max(dot(n, v), 0.0), 3.0);
    float3 keyTint = dark ? float3(1.18, 1.10, 1.0) : float3(1.36, 1.28, 1.16);
    float3 fillTint = dark ? float3(0.34, 0.42, 0.52) : float3(0.46, 0.54, 0.64);
    float3 rimTint = dark ? float3(0.95, 1.0, 1.1) : float3(1.12, 1.06, 0.96);
    float3 lit =
        m.albedo * (keyTint * diffKey + fillTint * diffFill * 0.4 + float3(0.32, 0.3, 0.26) * bounce * 0.32) * ao;
    lit += mix(m.albedo, rimTint, 0.45) * fresnel * (dark ? 0.75 : 0.34) * ao;
    float s = pow(max(dot(n, normalize(keyDir + v)), 0.0), m.power) * m.spec;
    if (hit.mat == 3) {
        s += pow(max(dot(n, normalize(normalize(float3(-0.35, 0.65, 0.85)) + v)), 0.0), 180.0) * 0.95;
    }
    lit += float3(s) + m.emissive;
    if (u.bird.gaze.z > 0.5 && hit.mat == 1) {
        lit += m.albedo * fresnel * 0.42;
    }
    lit = mono ? float3(dot(lit, float3(0.3, 0.6, 0.1))) : lit;
    return pow(acesFilm(lit), float3(1.0 / 2.2));
}

static inline half4 birdAt(float2 p, constant BirdUniforms &u, float spin) {
    float3 ro = u.camera.xyz;
    float3 ww = normalize(u.target.xyz - ro);
    float3 uu = normalize(cross(ww, float3(0.0, 1.0, 0.0)));
    float3 vv = cross(uu, ww);
    float3 rd = normalize(p.x * uu + p.y * vv + u.camera.w * ww);
    Hit hit;
    float t = marchBird(ro, rd, u, spin, hit);
    if (t < 0.0) {
        return half4(0.0h);
    }
    return half4(half3(shade(ro + rd * t, rd, hit, u, spin)), 1.0h);
}

fragment half4 birdFragment(VertexOut in [[stage_in]], constant BirdUniforms &u [[buffer(0)]]) {
    float2 res = max(u.resolution, float2(1.0));
    float2 p = (2.0 * float2(in.position.x, res.y - in.position.y) - res) / res.y;
    float sweep = u.bird.move.z;
    if (abs(sweep) < 0.05) {
        return birdAt(p, u, u.bird.gaze.w);
    }
    half4 acc = half4(0.0h);
    for (int i = 0; i < 5; ++i) {
        acc += birdAt(p, u, u.bird.gaze.w + sweep * (float(i) / 4.0 - 0.5));
    }
    return acc / 5.0h;
}
