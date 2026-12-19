import CooeeCore
import SwiftUI

internal enum BirdPose: Float, Sendable, Hashable {
    case idle = 0
    case working = 1
    case needs = 2
    case done = 3
    case fail = 4
    case thinking = 5
    case listening = 6
    case speaking = 7

    internal init(_ state: LaneState) {
        switch state {
        case .idle: self = .idle
        case .working: self = .working
        case .needs: self = .needs
        case .done, .merged: self = .done
        case .fail: self = .fail
        }
    }
}

internal struct BirdFrame: Hashable, Sendable {
    internal static let stillTime: Float = 1.6

    internal var pose: BirdPose
    internal var time = stillTime
    internal var from = BirdPose.idle
    internal var weight: Float = 0
    internal var poke: Float = 0
    internal var talk: Float = 0
    internal var blink: Float = 0
    internal var pet: Float = 0
    internal var flutter: Float = 0
    internal var gaze = SIMD2<Float>.zero
    internal var mood = SIMD4<Float>.zero
    internal var peck: Float = 0
    internal var stretch: Float = 0
    internal var spin: Float = 0
    internal var blur: Float = 0
    internal var ball: Float = 0
    internal var scale: Float = 1
    internal var lift: Float = 0
    internal var facing: Float = 0
    internal var hatch = SIMD4<Float>.zero
    internal var shell = SIMD2<Float>.zero
    internal var mono = false

    internal func uniforms(_ bird: BirdLook, dark: Bool, pixels: SIMD2<Float>) -> BirdUniforms {
        let colors = bird.colors
        var data = BirdData()
        data.bodyAndSeed = SIMD4(colors.body, 0)
        data.crestAndKind = SIMD4(colors.crest, Float(BirdSpecies.allCases.firstIndex(of: bird.species) ?? 0))
        data.beakAndPose = SIMD4(colors.beak, pose.rawValue)
        data.wingAndFlags = SIMD4(colors.wing, mono ? 1 : 0)
        data.posAndScale = SIMD4(0, 0.55 * (1 - scale) + lift, 0, max(scale, 0.001))
        data.motion = SIMD4(poke, talk, colors.yaw + (0.55 - colors.yaw) * facing, blink)
        data.gaze = SIMD4(gaze.x, gaze.y, 0, spin)
        data.feel = SIMD4(from.rawValue, weight, pet, flutter)
        data.move = SIMD4(peck, stretch, blur, ball)
        data.mood = mood
        data.hatch = hatch
        data.shell = SIMD4(shell.x, shell.y, 0, 0)
        return BirdUniforms(resolution: pixels, time: time, target: SIMD4(0, 0.60, 0, dark ? 1 : 0), bird: data)
    }
}

internal struct PoseBlend: Sendable, Equatable {
    internal static let seconds: Float = 0.25

    internal private(set) var pose: BirdPose
    private var from: BirdPose
    private var start = -Float.infinity
    private var startWeight: Float = 0

    internal init(_ pose: BirdPose) {
        self.pose = pose
        from = pose
    }

    internal func weight(at time: Float) -> Float { max(0, startWeight - (time - start) / Self.seconds) }

    internal mutating func turn(to next: BirdPose, at time: Float) {
        guard next != pose else { return }
        let leaving = Self.eased(weight(at: time))
        let shown = 1 - leaving
        if next == from || shown >= leaving {
            startWeight = Self.uneased(shown)
            from = pose
        } else {
            startWeight = Self.uneased(leaving)
        }
        (pose, start) = (next, time)
    }

    internal func apply(at time: Float, to frame: inout BirdFrame) {
        frame.pose = pose
        frame.from = from
        frame.weight = weight(at: time)
    }

    internal static func eased(_ weight: Float) -> Float { weight * weight * (3 - 2 * weight) }

    private static func uneased(_ share: Float) -> Float { 0.5 - sin(asin(1 - 2 * min(max(share, 0), 1)) / 3) }
}

internal enum BirdCurve {
    internal static func bump(_ time: Float, start: Float, length: Float) -> Float {
        let phase = (time - start) / length
        return phase <= 0 || phase >= 1 ? 0 : sin(phase * .pi)
    }

    internal static func hold(_ time: Float, rise: Float, stay: Float) -> Float {
        let rising = min(max(time / rise, 0), 1)
        let down = min(max((time - rise - stay) / rise, 0), 1)
        return rising * rising * (3 - 2 * rising) * (1 - down * down * (3 - 2 * down))
    }

    internal static func poke(_ time: Float) -> Float {
        guard time.isFinite, time >= 0 else { return 0 }
        if time < 0.08 { return time / 0.08 }
        let settle = time - 0.08
        return max(-0.4, exp(-settle * 6) * cos(settle * 2 * .pi * 2.5))
    }
}

internal enum Drift {
    internal static let perkSeconds: Float = 600

    internal static func hour(_ date: Date, _ calendar: Calendar) -> Float {
        let parts = calendar.dateComponents([.hour, .minute], from: date)
        return Float(parts.hour ?? 12) + Float(parts.minute ?? 0) / 60
    }

    internal static func value(hour: Float, sinceDone: Float?) -> Float {
        let evening = smooth((hour - 22) / 1.5)
        let morning = 1 - smooth((hour - 5) / 1.5)
        let night = 0.85 * (hour >= 12 ? evening : morning)
        let perk = sinceDone.map { $0 >= 0 && $0 < perkSeconds ? exp(-$0 / 180) * (1 - $0 / perkSeconds) : 0 } ?? 0
        return min(max(perk - night * (1 - perk), -1), 1)
    }

    internal static func gated(_ drift: Float, pose: BirdPose) -> Float { pose == .needs || pose == .fail ? 0 : drift }

    private static func smooth(_ value: Float) -> Float {
        let share = min(max(value, 0), 1)
        return share * share * (3 - 2 * share)
    }
}

internal enum Notice {
    internal static let limit = SIMD2<Float>(1.0, 0.7)
    internal static let near: Float = 1.2
    internal static let perkSeconds: Float = 1.6

    internal static func gaze(toward point: SIMD2<Float>?) -> SIMD2<Float> {
        guard let point else { return .zero }
        let reach = max(0, 1 - max((point * point).sum().squareRoot() - near, 0) / 0.4)
        return (point * SIMD2(1.0, 1.1) * reach).clamped(lowerBound: -limit, upperBound: limit)
    }

    internal static func perk(_ time: Float, to frame: inout BirdFrame) {
        guard time >= 0, time < perkSeconds else { return }
        frame.mood.x = max(frame.mood.x, BirdCurve.hold(time, rise: 0.08, stay: 0.7))
        frame.mood.z += 0.06 * BirdCurve.bump(time, start: 0, length: 0.3)
        frame.flutter = max(frame.flutter, BirdCurve.bump(time, start: 0.05, length: 0.9))
    }

    internal static func hover(_ time: Float, active: Bool, to frame: inout BirdFrame) {
        guard active else { return }
        frame.flutter = max(frame.flutter, BirdCurve.bump(time, start: 0, length: 0.5))
    }
}

/// How much a live bird moves: all of it, at a lower frame rate on Low Power, or only blinks and its mood face.
public enum Calm: Sendable, Equatable {
    case full, lowPower, reduceMotion

    internal func fps(visible: Bool) -> Int { visible ? (self == .lowPower ? 15 : 30) : 0 }

    internal func keep(_ frame: BirdFrame) -> BirdFrame {
        guard self == .reduceMotion else { return frame }
        var kept = BirdFrame(pose: frame.pose, from: frame.from, weight: frame.weight, mono: frame.mono)
        kept.blink = frame.blink
        kept.mood = SIMD4(frame.mood.x, 0, 0, 0)
        return kept
    }
}
