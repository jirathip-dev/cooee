// Port of assets/birds/shaders/include/BirdShape.h.

fn browArc(p: vec3<f32>, arch: f32) -> f32 {
    let m = vec3<f32>(0.0, 0.012 * arch, 0.0);
    return min(sdCapsule(p, vec3<f32>(-0.031, 0.0, 0.0), m, 0.0095), sdCapsule(p, m, vec3<f32>(0.031, 0.0, 0.0), 0.0095));
}

fn shellShape(bq: vec3<f32>, inflate: f32) -> f32 {
    return sdEllipsoid(bq, vec3<f32>(0.385, 0.365, 0.372) + inflate);
}

fn galahCrest(bq: vec3<f32>, perk: f32, wig: f32) -> f32 {
    let cap = sdEllipsoid(bq - vec3<f32>(0.0, 0.012, -0.006), vec3<f32>(0.39, 0.37, 0.378));
    let hairline = -(bq.y - 0.215 + 0.045 * cos(bq.x * 4.0) - 0.06 * bq.z);
    let d = smax(cap, hairline, 0.06);
    var tq = bq - vec3<f32>(wig, 0.31 + perk * 0.05, -0.03);
    tq = rotYZ(tq, 0.55 + perk * 0.5);
    let tuft = sdEllipsoid(tq, vec3<f32>(0.11, 0.08 + perk * 0.05, 0.17));
    return smin(d, tuft, 0.09);
}

fn cockatooCrest(bq: vec3<f32>, perk: f32, wig: f32) -> f32 {
    let p = perk * 0.35;
    var d = 1e5;
    for (var i = 0; i < 4; i = i + 1) {
        let s = f32(i) - 1.5;
        let x = s * 0.075;
        let zb = 0.08 - abs(s) * 0.05;
        let h = 0.53 - abs(s) * 0.04 + p * (1.0 - abs(s) * 0.2);
        d = min(d, sdPlume(bq, vec3<f32>(x * 0.4, 0.30, zb), vec3<f32>(x * 0.9 + wig, h - 0.02, zb - 0.02),
                           vec3<f32>(x * 1.5 + wig * 1.4, h + 0.04, zb + 0.09), 0.048 - abs(s) * 0.004,
                           0.036 - abs(s) * 0.003, 0.016));
    }
    return d;
}

fn budgieCrest(bq: vec3<f32>, perk: f32, wig: f32) -> f32 {
    let region = max(-(bq.z - 0.06 - 0.12 * bq.y), -(bq.y + 0.03 - 0.25 * bq.z));
    let face = smax(shellShape(bq, 0.01), region, 0.03);
    let tuft = sdPlume(bq, vec3<f32>(0.0, 0.33, 0.10), vec3<f32>(0.0, 0.42 + perk * 0.2, 0.12),
                       vec3<f32>(0.0 + wig, 0.45 + perk * 0.25, 0.06), 0.045, 0.03, 0.012);
    return smin(face, tuft, 0.03);
}

fn wrenCrest(bq: vec3<f32>, perk: f32) -> f32 {
    let cap = sdEllipsoid(bq - vec3<f32>(0.0, 0.016, -0.004), vec3<f32>(0.388, 0.368, 0.376));
    let d = smax(cap, -(bq.y - 0.17 + 0.04 * cos(bq.x * 3.8)), 0.024);
    let ep = vec3<f32>(abs(bq.x), bq.y, bq.z);
    let ear = smax(shellShape(bq, 0.012), sdSphere(ep - vec3<f32>(0.29, 0.04, 0.17), 0.075), 0.02);
    let tail = sdPlume(bq, vec3<f32>(0.0, -0.04, -0.31), vec3<f32>(0.0, 0.14, -0.56),
                       vec3<f32>(0.03, 0.44 + perk * 0.3, -0.72), 0.09, 0.085, 0.06);
    return min(min(d, ear), tail);
}

fn kookaburraCrest(bq: vec3<f32>, perk: f32, wig: f32) -> f32 {
    let t1 = sdCapsule(bq, vec3<f32>(0.0, 0.32, 0.02), vec3<f32>(0.01 + wig, 0.44 + perk * 0.2, -0.06), 0.06);
    let t2 = sdCapsule(bq, vec3<f32>(-0.06, 0.31, -0.03), vec3<f32>(-0.10 - wig, 0.41 + perk * 0.2, -0.10), 0.05);
    let t3 = sdCapsule(bq, vec3<f32>(0.06, 0.31, -0.03), vec3<f32>(0.10 + wig, 0.41 + perk * 0.2, -0.10), 0.05);
    return smin(t1, min(t2, t3), 0.04);
}

fn crestShape(kind: i32, bq: vec3<f32>, perk: f32, wig: f32) -> f32 {
    switch (kind) {
        case 0: { return galahCrest(bq, perk, wig); }
        case 1: { return cockatooCrest(bq, perk, wig); }
        case 2: { return budgieCrest(bq, perk, wig); }
        case 3: { return wrenCrest(bq, perk); }
        default: { return kookaburraCrest(bq, perk, wig); }
    }
}

fn beakShape(kind: i32, bq: vec3<f32>, chirp: f32) -> Hit {
    let up = chirp * 0.022;
    let drop = chirp * 0.055;
    if (kind == 3) {
        let u1 = sdRoundCone(bq, vec3<f32>(0.0, 0.0, 0.34), vec3<f32>(0.0, -0.005 + up, 0.47), 0.032, 0.006);
        let l1 = sdRoundCone(bq, vec3<f32>(0.0, -0.02, 0.34), vec3<f32>(0.0, -0.03 - drop, 0.44), 0.026, 0.006);
        return Hit(min(u1, l1), 5, bq);
    }
    if (kind == 4) {
        let u1 = sdRoundCone(bq, vec3<f32>(0.0, 0.01, 0.31), vec3<f32>(0.0, -0.025 + up, 0.60), 0.065, 0.016);
        let l1 = sdRoundCone(bq, vec3<f32>(0.0, -0.045, 0.31), vec3<f32>(0.0, -0.05 - drop, 0.56), 0.05, 0.014);
        return minHit(Hit(u1, 5, bq), Hit(l1, 10, bq));
    }
    var size = 1.0;
    if (kind == 1) {
        size = 1.18;
    } else if (kind == 2) {
        size = 0.92;
    }
    let b = bq / size;
    let u1 = sdPlume(b, vec3<f32>(0.0, -0.005, 0.335), vec3<f32>(0.0, -0.005 + up, 0.44), vec3<f32>(0.0, -0.07 + up, 0.475),
                     0.058, 0.04, 0.010);
    let l1 = sdRoundCone(b, vec3<f32>(0.0, -0.04, 0.335), vec3<f32>(0.0, -0.06 - drop, 0.41), 0.044, 0.014);
    return Hit(min(u1, l1) * size, 5, bq);
}

fn wingShape(bq: vec3<f32>, lift: f32, flap: f32) -> f32 {
    var wp = vec3<f32>(abs(bq.x), bq.y, bq.z) - vec3<f32>(0.28, 0.07, -0.03);
    wp = rotXY(wp, lift + flap);
    wp = rotYZ(wp, -0.3);
    return sdEllipsoid(wp - vec3<f32>(0.05, -0.13, 0.0), vec3<f32>(0.07, 0.19, 0.22));
}

fn eyesShape(bq: vec3<f32>, o: Pose, eyeShift: vec2<f32>) -> f32 {
    let eyeL = bq - vec3<f32>(-0.09 + eyeShift.x, 0.07 + eyeShift.y, 0.345);
    let eyeR = bq - vec3<f32>(0.09 + eyeShift.x, 0.07 + eyeShift.y, 0.345);
    let closure = max(o.closure, saturate(o.happy * 2.0) * 0.9);
    let halfH = mix(0.048 * o.eyeOpen, 0.004, closure);
    if (o.cross_ > 0.5) {
        let a = vec3<f32>(-0.03, -0.03, 0.0);
        let c = vec3<f32>(0.03, 0.03, 0.0);
        let f = vec3<f32>(1.0, -1.0, 1.0);
        return min(min(sdCapsule(eyeL, a, c, 0.012), sdCapsule(eyeL, a * f, c * f, 0.012)),
                   min(sdCapsule(eyeR, a, c, 0.012), sdCapsule(eyeR, a * f, c * f, 0.012)));
    }
    if (o.happy > 0.5) {
        let a = vec3<f32>(-0.036, -0.014, 0.0);
        let m = vec3<f32>(0.0, 0.02, 0.012);
        let e = vec3<f32>(0.036, -0.014, 0.0);
        return min(min(sdCapsule(eyeL, a, m, 0.015), sdCapsule(eyeL, m, e, 0.015)),
                   min(sdCapsule(eyeR, a, m, 0.015), sdCapsule(eyeR, m, e, 0.015)));
    }
    return min(sdCapsule(eyeL, vec3<f32>(0.0, -halfH, 0.0), vec3<f32>(0.0, halfH, 0.0), 0.03),
               sdCapsule(eyeR, vec3<f32>(0.0, -halfH, 0.0), vec3<f32>(0.0, halfH, 0.0), 0.03));
}

fn browsShape(bq: vec3<f32>, o: Pose, eyeShift: vec2<f32>) -> f32 {
    if (o.brow <= 0.02) {
        return 1e5;
    }
    var bL = bq - vec3<f32>(-0.092 + eyeShift.x * 0.5, o.browRaise + o.browCock, 0.34);
    var bR = bq - vec3<f32>(0.092 + eyeShift.x * 0.5, o.browRaise, 0.34);
    bL = rotXY(bL, o.browTilt - o.browCock * 6.0);
    bR = rotXY(bR, -o.browTilt);
    return min(browArc(bL, o.browArch), browArc(bR, o.browArch)) + (1.0 - o.brow) * 0.012;
}
