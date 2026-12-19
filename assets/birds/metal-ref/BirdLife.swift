import CooeeCore

internal enum BirdMove: String, CaseIterable, Sendable {
    case glance, headTurn, weightShift, flutter, hop, laugh

    internal func apply(_ time: Float, length: Float, target: SIMD2<Float>, to frame: inout BirdFrame) {
        switch self {
        case .glance:
            frame.gaze += target * BirdCurve.hold(time, rise: 0.2, stay: max(length - 0.4, 0))
        case .headTurn:
            frame.gaze += target * BirdCurve.hold(time, rise: 0.6, stay: max(length - 1.2, 0))
        case .weightShift:
            frame.mood.y += target.x * BirdCurve.hold(time, rise: 0.5, stay: max(length - 1, 0))
        case .flutter:
            frame.flutter = max(frame.flutter, BirdCurve.bump(time, start: 0, length: 0.9))
        case .hop:
            let twice = target.y > 0.5 ? BirdCurve.bump(time, start: length * 1.2, length: length) : 0
            frame.mood.z += target.x * (BirdCurve.bump(time, start: 0, length: length) + twice)
        case .laugh:
            frame.mood.w = max(frame.mood.w, BirdCurve.hold(time, rise: 0.15, stay: max(length - 0.3, 0)))
        }
    }
}

internal struct Personality: Sendable, Equatable {
    internal static let standard = Personality(
        gap: 3...9, blinkGap: 2.5...6, weights: [.glance: 2, .headTurn: 2, .weightShift: 2, .flutter: 1, .hop: 0.5],
        reach: 1, pace: 1)

    internal let gap: ClosedRange<Float>
    internal let blinkGap: ClosedRange<Float>
    internal let weights: [BirdMove: Float]
    internal let reach: Float
    internal let pace: Float

    internal static func of(_ species: BirdSpecies) -> Personality {
        switch species {
        case .kookaburra:
            Personality(
                gap: 1.6...5, blinkGap: 2...5,
                weights: [.glance: 2, .headTurn: 1.5, .weightShift: 3, .flutter: 2, .hop: 1, .laugh: 1.6], reach: 1,
                pace: 1.15)
        case .galah:
            Personality(
                gap: 2.5...7, blinkGap: 2.5...6,
                weights: [.glance: 1, .headTurn: 3, .weightShift: 2.5, .flutter: 1.5, .hop: 1.5], reach: 1.45, pace: 0.9
            )
        case .cockatoo:
            Personality(
                gap: 1.2...3.6, blinkGap: 2...5,
                weights: [.glance: 3, .headTurn: 1, .weightShift: 1, .flutter: 3, .hop: 2.5], reach: 1.1, pace: 1.6)
        case .wren:
            Personality(
                gap: 6...14, blinkGap: 3.5...8,
                weights: [.glance: 3, .headTurn: 2.5, .weightShift: 0.4, .flutter: 0.3, .hop: 0.2], reach: 0.7,
                pace: 0.7)
        case .budgie:
            .standard
        }
    }
}

internal struct Seeded: Sendable {
    private var state: UInt64

    internal init(_ seed: UInt64) { state = seed }

    internal mutating func unit() -> Float {
        state &+= 0x9E37_79B9_7F4A_7C15
        var mixed = state
        mixed = (mixed ^ (mixed >> 30)) &* 0xBF58_476D_1CE4_E5B9
        mixed = (mixed ^ (mixed >> 27)) &* 0x94D0_49BB_1331_11EB
        return Float((mixed ^ (mixed >> 31)) >> 40) / Float(1 << 24)
    }

    internal mutating func pick(_ range: ClosedRange<Float>) -> Float {
        range.lowerBound + unit() * (range.upperBound - range.lowerBound)
    }

    internal mutating func side() -> Float { coin(0.5) * 2 - 1 }

    internal mutating func coin(_ chance: Float) -> Float { unit() < chance ? 1 : 0 }
}

internal struct BirdAct: Sendable, Equatable {
    internal enum Kind: Sendable, Equatable {
        case blink, doubleBlink
        case move(BirdMove)
    }

    internal let kind: Kind
    internal var start: Float
    internal let length: Float
    internal var target = SIMD2<Float>.zero

    internal var ends: Float { start + length * (kind == .move(.hop) && target.y > 0.5 ? 2.2 : 1) + 0.3 }

    internal func apply(_ time: Float, to frame: inout BirdFrame) {
        switch kind {
        case .blink:
            frame.blink = max(frame.blink, BirdCurve.bump(time, start: 0, length: length))
        case .doubleBlink:
            let second = BirdCurve.bump(time, start: length + 0.1, length: length)
            frame.blink = max(frame.blink, BirdCurve.bump(time, start: 0, length: length), second)
        case .move(let move):
            move.apply(time, length: length, target: target, to: &frame)
        }
    }
}

internal enum Ambient {
    internal static let window: Float = 60

    internal static func plan(_ kind: Personality, seed: UInt64, seconds: Float, drift: Float = 0) -> [BirdAct] {
        let (sleepy, perky) = (max(-drift, 0), max(drift, 0))
        var rng = Seeded(seed)
        let pace = kind.pace * (1 - 0.45 * sleepy)
        var acts = blinks(kind, &rng, seconds: seconds, sleepy: sleepy, pace: pace)
        var time = rng.pick(kind.gap) * 0.4
        while time < seconds {
            let act = stage(choose(kind, &rng, sleepy: sleepy, perky: perky), kind, &rng, at: time, pace: pace)
            acts.append(act)
            time = act.start + act.length + rng.pick(kind.gap) * (1 + 1.2 * sleepy) * (1 - 0.35 * perky)
        }
        return acts.sorted { $0.start < $1.start }
    }

    internal static func around(_ time: Float, _ kind: Personality, seed: UInt64, drift: Float = 0) -> [BirdAct] {
        let index = max(Int((time / window).rounded(.down)), 0)
        let tinted = (drift * 4).rounded() / 4
        return [index - 1, index].filter { $0 >= 0 }.flatMap { part in
            plan(kind, seed: seed &+ UInt64(part) &* 0x2545_F491_4F6C_DD1D, seconds: window, drift: tinted).map {
                var act = $0
                act.start += Float(part) * window
                return act
            }
        }
    }

    internal static func apply(_ acts: [BirdAct], at time: Float, to frame: inout BirdFrame) {
        for act in acts where time >= act.start && time < act.ends { act.apply(time - act.start, to: &frame) }
    }

    private static func blinks(
        _ kind: Personality, _ rng: inout Seeded, seconds: Float, sleepy: Float, pace: Float
    ) -> [BirdAct] {
        var acts: [BirdAct] = []
        var time = rng.pick(0.5...2)
        while time < seconds {
            let double = rng.unit() < 0.28 * (1 - 0.6 * sleepy)
            let length = 0.18 * (1 + 1.6 * sleepy) / min(pace, 1.2)
            acts.append(BirdAct(kind: double ? .doubleBlink : .blink, start: time, length: length))
            time += rng.pick(kind.blinkGap) * (1 + 0.8 * sleepy)
        }
        return acts
    }

    private static func choose(_ kind: Personality, _ rng: inout Seeded, sleepy: Float, perky: Float) -> BirdMove {
        let curious: Set<BirdMove> = [.glance, .headTurn, .flutter]
        let tinted = kind.weights.map { move, weight in
            (move, weight * (move == .weightShift ? 1 : 1 - 0.7 * sleepy) * (curious.contains(move) ? 1 + perky : 1))
        }
        .sorted { $0.0.rawValue < $1.0.rawValue }
        var roll = rng.unit() * tinted.reduce(0) { $0 + $1.1 }
        for (move, weight) in tinted {
            roll -= weight
            if roll <= 0 { return move }
        }
        return tinted.last?.0 ?? .glance
    }

    private static func stage(
        _ move: BirdMove, _ kind: Personality, _ rng: inout Seeded, at time: Float, pace: Float
    ) -> BirdAct {
        let reach = kind.reach
        let act = { (length: Float, target: SIMD2<Float>) in
            BirdAct(kind: .move(move), start: time, length: length, target: target)
        }
        switch move {
        case .glance:
            let target = SIMD2(rng.side() * rng.pick(0.6...1.1), rng.pick(-0.3...0.6))
            return act(rng.pick(0.9...1.8) / pace, target)
        case .headTurn:
            let target = SIMD2(rng.side() * rng.pick(0.5...0.9) * reach, rng.pick(-0.15...0.25))
            return act(rng.pick(2.4...4.2) / pace, target)
        case .weightShift:
            let length = rng.pick(1.8...3.6) / pace
            return act(length, SIMD2(rng.side() * 0.07 * reach, 0))
        case .flutter:
            return act(0.9, .zero)
        case .hop:
            return act(0.35 / min(pace, 1.3), SIMD2(0.05 * reach, rng.coin(0.4)))
        case .laugh:
            return act(rng.pick(1.2...1.8), .zero)
        }
    }
}
