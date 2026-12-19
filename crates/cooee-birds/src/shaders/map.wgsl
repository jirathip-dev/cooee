// Port of assets/birds/shaders/include/BirdMap.h.

const kBallC: vec3<f32> = vec3<f32>(0.0, 0.05, 0.0);
const kBallR: f32 = 0.42;
const kCrestBase: vec3<f32> = vec3<f32>(0.0, 0.30, 0.04);

struct BirdSpace {
    bq: vec3<f32>,
    feet: vec3<f32>,
    look: vec2<f32>,
};

fn birdSpace(p: vec3<f32>, o: Pose, spin: f32) -> BirdSpace {
    let b = u.bird;
    let look = clamp(b.gaze.xy + o.look, vec2<f32>(-1.2), vec2<f32>(1.2));
    let yaw = clamp(b.motion.z + look.x * 0.35, -0.9, 0.9);
    let qFeet = rotXZ(p, yaw * 0.65 + spin);
    var q = p;
    q.y = q.y - o.hop;
    let sx = 1.0 + o.squash;
    q = vec3<f32>(q.x / sx, q.y * max(sx, 0.74), q.z / sx);
    q.y = q.y - 0.12;
    q = rotXY(q, o.sway);
    q = rotYZ(q, o.lean - look.y * 0.12);
    q = rotXZ(q, yaw + spin);
    q.y = q.y + 0.12;
    return BirdSpace(q - vec3<f32>(0.0, 0.43, 0.0), qFeet, look);
}

fn hullShape(bq: vec3<f32>, kind: i32, o: Pose, flap: f32, ball: f32) -> Hit {
    let limbs = 1.0 - sstep(0.0, 0.6, 1.0 - ball);
    var tailLen = 1.0;
    if (kind == 3) {
        tailLen = 0.0;
    }
    let dTorso = sdEllipsoid(bq - kBallC * ball, mix(vec3<f32>(0.385, 0.365, 0.372), vec3<f32>(kBallR), vec3<f32>(ball)));
    let dTail = sdRoundCone(bq, vec3<f32>(0.0, -0.10, -0.30), vec3<f32>(0.0, -0.06, -0.30 - 0.17 * tailLen), 0.10, 0.04) +
                limbs * 0.16;
    let dBody = smin(dTorso, dTail, 0.06);
    let dWing = wingShape(bq, o.wingLift, flap) + limbs * 0.12;
    let dBack = smax(sdEllipsoid(bq - vec3<f32>(0.0, 0.02, -0.03), vec3<f32>(0.39, 0.37, 0.375)), bq.z + 0.17 - 0.1 * bq.y, 0.05);
    var dWingAll = dWing;
    if (kind == 0 || kind == 4) {
        dWingAll = min(dWing, dBack);
    }
    var mat = 1;
    if (dWingAll < dBody - 0.004) {
        mat = 8;
    }
    return Hit(smin(dBody, dWing, 0.04), mat, bq);
}

fn morphedCrest(kind: i32, bq: vec3<f32>, o: Pose, ball: f32) -> f32 {
    let grown = sstep(0.25, 0.85, 1.0 - ball);
    let cs = mix(0.3, 1.0, grown);
    let cq = rotXZ(bq - kCrestBase, (1.0 - grown) * 2.4);
    return crestShape(kind, kCrestBase + cq / cs, o.crestPerk, o.wig) * cs + (1.0 - grown) * 0.05;
}

fn mapBird(worldP: vec3<f32>, time: f32, spin: f32) -> Hit {
    let b = u.bird;
    let scale = max(b.posAndScale.w, 0.01);
    let p = (worldP - b.posAndScale.xyz) / scale;
    let kind = i32(round(b.crestAndKind.w));
    let seed = b.bodyAndSeed.w;
    let ball = clamp(b.move_.w, 0.0, 1.0);
    let limbs = 1.0 - sstep(0.0, 0.6, 1.0 - ball);
    let face = 1.0 - sstep(0.5, 1.0, 1.0 - ball);
    let o = birdPose(time);
    let s = birdSpace(p, o, spin);
    let bq = s.bq;
    let ph = fract(time * kLoopHz + seed * 0.37) * kTau;
    var h = hullShape(bq, kind, o, sin(ph * 2.0) * o.flap, ball);
    h.d = h.d * scale;
    let fq = vec3<f32>(abs(s.feet.x), s.feet.y - o.hop * 0.45, s.feet.z);
    let dFeet = sdEllipsoid(fq - vec3<f32>(0.11, 0.05, 0.05), vec3<f32>(0.07, 0.04, 0.09)) + limbs * 0.1;
    let eyeShift = vec2<f32>(clamp(s.look.x * 0.026, -0.03, 0.03), clamp(s.look.y * 0.022, -0.022, 0.022));
    let beak = beakShape(kind, bq, o.chirp);
    var dMouth = 1e5;
    if (o.chirp > 0.12) {
        dMouth = sdEllipsoid(bq - vec3<f32>(0.0, -0.04 - o.chirp * 0.02, 0.375), vec3<f32>(0.03, 0.02 + o.chirp * 0.025, 0.03));
    }
    let sunk = face * 0.07;
    h = minHit(h, Hit(morphedCrest(kind, bq, o, ball) * scale, 2, bq));
    h = minHit(h, Hit((eyesShape(bq, o, eyeShift) + sunk) * scale, 3, bq));
    h = minHit(h, Hit((dMouth + sunk) * scale, 4, bq));
    h = minHit(h, Hit((browsShape(bq, o, eyeShift) + sunk) * scale, 11, bq));
    h = minHit(h, Hit((beak.d + face * 0.14) * scale, beak.mat, bq));
    h = minHit(h, Hit(dFeet * scale, 6, s.feet));
    h = minHit(h, bitsHit(bq, scale));
    return minHit(h, eggHit(worldP));
}
