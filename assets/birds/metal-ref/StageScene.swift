import CooeeCore

internal enum BirdArrival: Sendable, Equatable {
    case here, arriving, hatching, loading, leaving
}

internal struct StagedBird: Equatable, Sendable {
    internal let id: String
    internal let look: BirdLook
    internal var state: LaneState
    internal var needsAt: SIMD2<Float>?
    internal var pose: BirdPose?
    internal var talk: Float = 0
    internal var arrival = BirdArrival.here
    internal var pecking = false

    internal var shown: BirdPose { pose ?? BirdPose(state) }
}

internal struct StageScene: Sendable {
    private struct Live: Sendable {
        internal var staged: StagedBird
        internal var blend: PoseBlend
        internal let seed: UInt64
        internal var poked = -Float.infinity
        internal var done: Float?
        internal var noticed: SIMD2<Float>?
        internal var noticedAt = -Float.infinity
        internal var pet: (began: Float, ended: Float?)?
        internal var talk: (level: Float, at: Float) = (0, 0)
        internal var move: BallMove?
        internal var pecked = -Float.infinity
        internal var began = false

        private static func isLook(_ kind: BirdAct.Kind) -> Bool {
            kind == .move(.glance) || kind == .move(.headTurn)
        }

        internal func acts(at time: Float, drift: Float) -> [BirdAct] {
            let acts = Ambient.around(time, Personality.of(staged.look.species), seed: seed, drift: drift)
            if noticed != nil { return acts.filter { !Self.isLook($0.kind) } }
            guard staged.state == .needs, let card = staged.needsAt else { return acts }
            return acts.map { act in
                guard Self.isLook(act.kind) else { return act }
                var toward = act
                toward.target = card
                return toward
            }
        }
    }

    private var live: [Live]

    internal init(birds: [StagedBird], seed: UInt64) {
        live = birds.enumerated().map { index, bird in
            Live(staged: bird, blend: PoseBlend(bird.shown), seed: seed &+ UInt64(index) &* 0x9E37_79B9)
        }
    }

    internal var ids: [String] { live.map(\.staged.id) }

    internal mutating func update(_ birds: [StagedBird], at time: Float) {
        for bird in birds {
            guard let index = live.firstIndex(where: { $0.staged.id == bird.id }) else { continue }
            let old = live[index].staged
            if BirdPose(bird.state) == .done, BirdPose(old.state) != .done { live[index].done = time }
            if old.pecking != bird.pecking { live[index].pecked = time }
            live[index].move = Self.move(live[index].move, from: old, to: bird, at: time, first: !live[index].began)
            live[index].began = true
            live[index].staged = bird
            live[index].blend.turn(to: bird.shown, at: time)
            let talk = live[index].talk
            let eased = min(max((time - talk.at) * 12, 0), 1)
            live[index].talk = (talk.level + (bird.talk - talk.level) * eased, time)
        }
    }

    internal mutating func step(to time: Float) {
        for index in live.indices where live[index].move?.done(at: time) == true { live[index].move = nil }
    }

    internal mutating func notice(_ point: SIMD2<Float>?, bird id: String, at time: Float = 0) {
        guard let index = live.firstIndex(where: { $0.staged.id == id }) else { return }
        if point != nil, live[index].noticed == nil { live[index].noticedAt = time }
        live[index].noticed = point
    }

    internal mutating func touch(_ touch: BirdTouch, bird id: String, at time: Float) {
        guard let index = live.firstIndex(where: { $0.staged.id == id }) else { return }
        switch touch {
        case .poke: live[index].poked = time
        case .petBegan: live[index].pet = (time, nil)
        case .pet: if live[index].pet == nil { live[index].pet = (time, nil) }
        case .petEnded: if live[index].pet?.ended == nil { live[index].pet?.ended = time }
        case .hatch: break
        }
    }

    internal func frame(_ id: String, at time: Float, hour: Float = 12) -> BirdFrame? {
        guard let bird = live.first(where: { $0.staged.id == id }) else { return nil }
        var frame = BirdFrame(pose: bird.blend.pose, time: time)
        bird.blend.apply(at: time, to: &frame)
        frame.gaze = Notice.gaze(toward: bird.noticed)
        frame.mood.x = Drift.gated(Drift.value(hour: hour, sinceDone: bird.done.map { time - $0 }), pose: frame.pose)
        if bird.move == nil {
            Ambient.apply(bird.acts(at: time, drift: frame.mood.x), at: time, to: &frame)
            Notice.hover(time - bird.noticedAt, active: bird.noticed != nil, to: &frame)
        }
        frame.poke = BirdCurve.poke(time - bird.poked)
        Notice.perk(time - bird.poked, to: &frame)
        frame.talk = bird.talk.level
        frame.pet = Self.petting(bird.pet, at: time)
        let ramp = PoseBlend.eased(min(max((time - bird.pecked) / PoseBlend.seconds, 0), 1))
        frame.peck = bird.staged.pecking ? ramp : (bird.move == nil ? 1 - ramp : 0)
        frame.facing = frame.peck
        bird.move?.apply(at: time, to: &frame)
        return frame
    }

    private static func move(_ move: BallMove?, from old: StagedBird, to new: StagedBird, at time: Float, first: Bool)
        -> BallMove?
    {
        switch (new.arrival, move) {
        case (.leaving, .leave), (.loading, .loading): return move
        case (.leaving, _): return .leave(start: time)
        case (_, .leave): return .enter(start: time)
        case (.loading, _): return .loading(since: time, arrived: nil)
        case (_, .loading(let since, nil)): return .loading(since: since, arrived: time)
        case (.arriving, _) where first: return .enter(start: time)
        case (.hatching, _) where first: return .hatch(start: time)
        default:
            let replied = old.pecking && !new.pecking && !first && ![.working, .fail, .needs].contains(new.state)
            return replied ? .landed(start: time) : move
        }
    }

    private static func petting(_ pet: (began: Float, ended: Float?)?, at time: Float) -> Float {
        guard let pet else { return 0 }
        let rise: Float = 0.3
        let held = BirdCurve.hold(time - pet.began, rise: rise, stay: .infinity)
        guard let ended = pet.ended else { return held }
        return held * (1 - min(max((time - ended) / rise, 0), 1))
    }
}
