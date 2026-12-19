// Port of assets/birds/shaders/include/BirdPose.h. Reads the bird from the module's `u` uniform.

const kTau: f32 = 6.2831853;
const kLoopHz: f32 = 1.5;
const kBoundR: f32 = 1.05;

struct Pose {
    hop: f32,
    sway: f32,
    lean: f32,
    crestPerk: f32,
    wig: f32,
    wingLift: f32,
    flap: f32,
    chirp: f32,
    look: vec2<f32>,
    squash: f32,
    eyeOpen: f32,
    closure: f32,
    happy: f32,
    brow: f32,
    browRaise: f32,
    browTilt: f32,
    browArch: f32,
    browCock: f32,
    cross_: f32,
};

fn restingPose(slow: f32) -> Pose {
    var o: Pose;
    o.hop = 0.0;
    o.sway = sin(slow) * 0.025;
    o.lean = 0.0;
    o.crestPerk = 0.0;
    o.wig = 0.0;
    o.wingLift = 0.1;
    o.flap = 0.0;
    o.chirp = 0.0;
    o.look = vec2<f32>(0.0);
    o.squash = sin(slow) * 0.014;
    o.eyeOpen = 1.0;
    o.closure = 0.0;
    o.happy = 0.0;
    o.brow = 0.0;
    o.browRaise = 0.2;
    o.browTilt = 0.0;
    o.browArch = 0.5;
    o.browCock = 0.0;
    o.cross_ = 0.0;
    return o;
}

fn workingPose(o0: Pose, ph: f32) -> Pose {
    var o = o0;
    let nod = 0.5 + 0.5 * sin(ph * 2.0);
    o.lean = 0.06 + nod * 0.14;
    o.hop = (1.0 - nod) * 0.03;
    o.sway = sin(ph) * 0.04;
    o.crestPerk = 0.03;
    o.wingLift = 0.25 + 0.22 * sin(ph * 2.0);
    o.look = vec2<f32>(0.12, -0.4);
    o.squash = (1.0 - nod) * 0.02;
    o.eyeOpen = 0.8;
    o.brow = 1.0;
    o.browRaise = 0.196;
    o.browArch = 0.35;
    return o;
}

fn needsPose(o0: Pose, ph: f32) -> Pose {
    var o = o0;
    let jump = 0.5 - 0.5 * cos(ph);
    o.hop = jump * 0.08;
    o.sway = sin(ph) * 0.05;
    o.crestPerk = 0.16;
    o.wingLift = 0.75 + 0.35 * sin(ph * 2.0);
    o.flap = 0.35;
    o.chirp = 0.45 + 0.35 * max(0.0, sin(ph));
    o.look = vec2<f32>(0.0, 0.25);
    o.squash = -jump * 0.04;
    o.eyeOpen = 1.12;
    o.brow = 1.0;
    o.browRaise = 0.226;
    o.browTilt = -0.14;
    o.browArch = 0.8;
    return o;
}

fn donePose(o0: Pose, ph: f32) -> Pose {
    var o = o0;
    let b = max(0.0, sin(ph));
    o.hop = b * 0.05;
    o.sway = sin(ph) * 0.05;
    o.crestPerk = 0.08;
    o.wingLift = 0.55 + 0.1 * sin(ph * 2.0);
    o.squash = -b * 0.03;
    o.happy = 1.0;
    o.brow = 0.9;
    o.browRaise = 0.222;
    o.browArch = 1.0;
    return o;
}

fn failPose(o0: Pose, ph: f32) -> Pose {
    var o = o0;
    o.hop = -0.02;
    o.lean = 0.16;
    o.sway = 0.13 + sin(ph) * 0.012;
    o.crestPerk = -0.12;
    o.wingLift = -0.12;
    o.look = vec2<f32>(-0.2, -0.6);
    o.squash = 0.05;
    o.eyeOpen = 0.72;
    o.brow = 1.0;
    o.browRaise = 0.178;
    o.browTilt = -0.30;
    o.browArch = 0.0;
    o.cross_ = 1.0;
    return o;
}

fn thinkingPose(o0: Pose, ph: f32) -> Pose {
    var o = o0;
    o.sway = -0.15 + sin(ph) * 0.07;
    o.lean = -0.06;
    o.hop = (0.5 + 0.5 * sin(ph)) * 0.008;
    o.crestPerk = 0.02 + 0.03 * sin(ph);
    o.wingLift = 0.08;
    o.look = vec2<f32>(0.85, 0.95);
    o.squash = sin(ph) * 0.012;
    o.brow = 1.0;
    o.browRaise = 0.212;
    o.browArch = 1.0;
    o.browCock = 0.02;
    return o;
}

fn listeningPose(o0: Pose, ph: f32) -> Pose {
    var o = o0;
    o.sway = 0.07 + sin(ph * 0.5) * 0.015;
    o.crestPerk = 0.05;
    o.look = vec2<f32>(0.0, 0.15);
    o.eyeOpen = 1.05;
    o.browRaise = 0.21;
    return o;
}

fn speakingPose(o0: Pose, ph: f32) -> Pose {
    var o = o0;
    o.lean = -0.04;
    o.sway = sin(ph) * 0.03;
    o.crestPerk = 0.1;
    o.wingLift = 0.3;
    o.look = vec2<f32>(0.0, 0.1);
    o.brow = 1.0;
    o.browRaise = 0.205;
    o.browArch = 0.8;
    return o;
}

fn posePhase(pose: i32, time: f32, seed: f32) -> Pose {
    let ph = fract(time * kLoopHz + seed * 0.37) * kTau;
    let slow = (time * kLoopHz * 0.25 + seed * 0.37) * kTau;
    var o = restingPose(slow);
    switch (pose) {
        case 1: { return workingPose(o, ph); }
        case 2: { return needsPose(o, ph); }
        case 3: { return donePose(o, ph); }
        case 4: { return failPose(o, ph); }
        case 5: { return thinkingPose(o, ph); }
        case 6: { return listeningPose(o, ph); }
        case 7: { return speakingPose(o, ph); }
        default: {
            o.sway = o.sway + 0.05;
            o.eyeOpen = 0.92;
            return o;
        }
    }
}

fn mixPose(a: Pose, b: Pose, k: f32) -> Pose {
    var o: Pose;
    o.hop = mix(a.hop, b.hop, k);
    o.sway = mix(a.sway, b.sway, k);
    o.lean = mix(a.lean, b.lean, k);
    o.crestPerk = mix(a.crestPerk, b.crestPerk, k);
    o.wig = mix(a.wig, b.wig, k);
    o.wingLift = mix(a.wingLift, b.wingLift, k);
    o.flap = mix(a.flap, b.flap, k);
    o.chirp = mix(a.chirp, b.chirp, k);
    o.look = mix(a.look, b.look, vec2<f32>(k));
    o.squash = mix(a.squash, b.squash, k);
    o.eyeOpen = mix(a.eyeOpen, b.eyeOpen, k);
    o.closure = mix(a.closure, b.closure, k);
    o.happy = mix(a.happy, b.happy, k);
    o.brow = mix(a.brow, b.brow, k);
    o.browRaise = mix(a.browRaise, b.browRaise, k);
    o.browTilt = mix(a.browTilt, b.browTilt, k);
    o.browArch = mix(a.browArch, b.browArch, k);
    o.browCock = mix(a.browCock, b.browCock, k);
    o.cross_ = mix(a.cross_, b.cross_, k);
    return o;
}

fn moodPose(o0: Pose, time: f32) -> Pose {
    let b = u.bird;
    var o = o0;
    let drift = clamp(b.mood.x, -1.0, 1.0);
    let s = max(-drift, 0.0);
    let p = max(drift, 0.0);
    let l = clamp(b.mood.w, 0.0, 1.0);
    let shake = sin(time * kTau * 3.0);
    o.eyeOpen = o.eyeOpen * (1.0 - 0.5 * s) + 0.14 * p;
    o.lean = o.lean + 0.08 * s - 0.06 * l;
    o.crestPerk = o.crestPerk + 0.16 * p - 0.12 * s + 0.12 * l;
    o.wingLift = o.wingLift - 0.06 * s;
    o.look.y = o.look.y + 0.12 * p - 0.25 * s;
    o.brow = max(o.brow, max(0.7 * s, 0.8 * p));
    o.browRaise = mix(mix(o.browRaise, 0.17, s), 0.228, p);
    o.browTilt = o.browTilt * (1.0 - s);
    o.browArch = mix(mix(o.browArch, 0.2, s), 1.0, p);
    o.squash = o.squash - (0.02 * p + b.mood.z * 0.5);
    o.sway = o.sway + b.mood.y + 0.02 * l * shake;
    o.hop = o.hop + b.mood.z + 0.02 * l * abs(shake);
    o.chirp = max(o.chirp, l * (0.45 + 0.35 * shake));
    o.happy = max(o.happy, l);
    return o;
}

fn restSide() -> f32 {
    if (u.bird.motion.z > 0.0) {
        return -1.0;
    }
    return 1.0;
}

fn pecked(o0: Pose, time: f32) -> Pose {
    let b = u.bird;
    var o = o0;
    let pw = clamp(b.move_.x, 0.0, 1.0);
    let pph = fract(time * kLoopHz) * kTau;
    let peck = pw * pow(0.5 - 0.5 * cos(pph), 2.5);
    o.lean = o.lean + peck * 0.62;
    o.look.y = o.look.y - peck * 0.9;
    o.chirp = max(o.chirp, sstep(0.55, 1.0, peck) * 0.75);
    o.crestPerk = o.crestPerk + peck * 0.1 - max(b.move_.y, 0.0) * 0.4;
    o.squash = o.squash + b.move_.y + peck * 0.04 + pw * 0.045 * sin(pph - 0.36 * kTau);
    return o;
}

fn birdPose(time: f32) -> Pose {
    let b = u.bird;
    let seed = b.bodyAndSeed.w;
    var o = posePhase(i32(round(b.beakAndPose.w)), time, seed);
    let fromW = clamp(b.feel.y, 0.0, 1.0);
    if (fromW > 0.001) {
        o = mixPose(o, posePhase(i32(round(b.feel.x)), time, seed), sstep(0.0, 1.0, fromW));
    }
    o.look.x = o.look.x * restSide();
    let poke = b.motion.x;
    let talk = b.motion.y;
    let pet = clamp(b.feel.z, 0.0, 1.0);
    let flutter = clamp(b.feel.w, 0.0, 1.0);
    let ph = fract(time * kLoopHz + seed * 0.37) * kTau;
    o.lean = o.lean + sin(time * 15.0 + seed) * 0.05 * talk - poke * 0.14 + pet * 0.13;
    o.sway = o.sway + sin(time * 6.4 + seed) * 0.06 * talk + pet * (0.12 + 0.035 * sin(time * kTau));
    o.hop = o.hop + abs(sin(time * 10.5 + seed)) * 0.04 * talk + max(poke, 0.0) * 0.025;
    o.crestPerk = o.crestPerk + poke * 0.3 + talk * 0.18 - pet * 0.12 + flutter * 0.12;
    o.wig = sin(ph) * 0.012 + flutter * sin(ph * 2.0) * 0.055;
    o.wingLift = max(mix(o.wingLift, 0.0, pet * 0.6), max(talk * 0.8, poke * 0.5));
    o.chirp = max(o.chirp, talk * (0.55 + 0.45 * sin(time * 22.0 + seed)));
    o.squash = o.squash + poke * 0.15 + talk * 0.04 * sin(time * 14.0 + seed) + pet * 0.05;
    o.look = mix(o.look, vec2<f32>(0.0, -0.2), vec2<f32>(pet));
    o.happy = max(o.happy, pet);
    o.brow = o.brow * (1.0 - pet);
    o.closure = max(max(o.closure, clamp(b.motion.w, 0.0, 1.0)), clamp(poke, 0.0, 1.0) * 0.85);
    return pecked(moodPose(o, time), time);
}
