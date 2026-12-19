import Metal

internal enum Spring {
    internal static func settle(_ time: Float, from start: Float, speed: Float, stiffness: Float) -> Float {
        (start + (speed + stiffness * start) * time) * exp(-stiffness * time)
    }

    internal static func speed(_ time: Float, from start: Float, speed: Float, stiffness: Float) -> Float {
        exp(-stiffness * time) * (speed - stiffness * time * (speed + stiffness * start))
    }
}

internal struct Opening: Equatable {
    internal static let stiffness: Float = 11
    internal static let kick: Float = 7

    internal let progress: Float
    internal let rate: Float

    internal static func enter(_ time: Float) -> Opening {
        let time = max(time, 0)
        return Opening(
            progress: 1 - Spring.settle(time, from: 1, speed: -kick, stiffness: stiffness),
            rate: -Spring.speed(time, from: 1, speed: -kick, stiffness: stiffness))
    }

    internal var ball: Float { 1 - PoseBlend.eased(min(max((progress - 0.35) / 0.62, 0), 1)) }
    internal var scale: Float { progress * (2.4 - 1.4 * progress) }
}

internal enum BallMove: Equatable, Sendable {
    case enter(start: Float)
    case loading(since: Float, arrived: Float?)
    case leave(start: Float)
    case landed(start: Float)
    case hatch(start: Float)

    internal static let turns: Float = 1.5 * 2 * .pi
    internal static let loopSpeed: Float = 2 * .pi / (2 / 3)
    internal static let shutter: Float = 1 / 120
    internal static let leaveSeconds: Float = 0.5
    internal static let openGap: Float = 2.6
    internal static let hopAir: Float = 5 / 12

    internal func done(at time: Float) -> Bool {
        switch self {
        case .enter(let start): time - start > 1
        case .loading(let since, let arrived): arrived.map { Self.opened(since, $0, at: time) } ?? false
        case .leave: false
        case .landed(let start): time - start > 14 / 12
        case .hatch(let start): time - start > Hatch.seconds
        }
    }

    internal func apply(at time: Float, to frame: inout BirdFrame) {
        switch self {
        case .enter(let start): Self.enter(time - start, to: &frame)
        case .loading(let since, let arrived): Self.loading(time - since, arrived.map { $0 - since }, to: &frame)
        case .leave(let start): Self.leave(min(time - start, Self.leaveSeconds), to: &frame)
        case .landed(let start): Self.landed(time - start, to: &frame)
        case .hatch(let start): Hatch.apply(time - start, to: &frame)
        }
    }

    private static func enter(_ time: Float, to frame: inout BirdFrame) {
        let opening = Opening.enter(time)
        frame.spin = -turns * (1 - opening.progress)
        frame.blur = turns * opening.rate * shutter
        frame.ball = opening.ball
        frame.scale = opening.scale
        frame.flutter = max(frame.flutter, BirdCurve.bump(time, start: 0.3, length: 0.36))
        frame.blink = max(frame.blink, BirdCurve.bump(time, start: 0.42, length: 0.17))
    }

    private static func leave(_ time: Float, to frame: inout BirdFrame) {
        let opening = Opening.enter(0.6 * (1 - time / leaveSeconds))
        frame.spin = turns * (1 - opening.progress)
        frame.blur = turns * opening.rate * 1.2 * shutter
        frame.ball = opening.ball
        frame.scale = time >= leaveSeconds ? 0 : opening.scale
    }

    private static func landed(_ time: Float, to frame: inout BirdFrame) {
        frame.facing = 1 - PoseBlend.eased(min(max(time * 1.5, 0), 1))
        let squash = 0.2 * exp(-(time - hopAir) * 5) * sin((time - hopAir) * 2 * .pi * 1.8)
        frame.stretch = time < hopAir ? -0.06 * sin(.pi * time / hopAir) : squash
        frame.lift = time < hopAir ? 0.12 * sin(.pi * time / hopAir) : 0
        frame.flutter = max(frame.flutter, BirdCurve.bump(time, start: 0.35, length: 0.65))
    }

    private struct Plan {
        internal let start: Float
        internal let target: Float
        internal let stiffness: Float
    }

    private static func plan(_ arrived: Float) -> Plan {
        let target = ((loopSpeed * arrived + 1.6) / (2 * .pi)).rounded(.up) * 2 * .pi
        let start = max(arrived, (target - openGap) / loopSpeed)
        return Plan(start: start, target: target, stiffness: 2 * loopSpeed / (target - loopSpeed * start))
    }

    private static func opened(_ since: Float, _ arrived: Float, at time: Float) -> Bool {
        time - since > plan(arrived - since).start + 1
    }

    private static func loading(_ time: Float, _ arrived: Float?, to frame: inout BirdFrame) {
        let breath = 0.06 * sin(loopSpeed * time)
        guard let arrived, case let plan = plan(arrived), time >= plan.start else {
            (frame.spin, frame.blur, frame.ball, frame.scale) = (loopSpeed * time, loopSpeed * shutter, 1, 1 + breath)
            return
        }
        let start = loopSpeed * plan.start - plan.target
        let since = time - plan.start
        let left = Spring.settle(since, from: start, speed: loopSpeed, stiffness: plan.stiffness)
        let progress = 1 - left / start
        frame.spin = plan.target + left
        frame.blur = Spring.speed(since, from: start, speed: loopSpeed, stiffness: plan.stiffness) * shutter
        frame.ball = Opening(progress: progress, rate: 0).ball
        frame.scale = 1 + breath * (1 - progress) + 0.1 * progress * (1 - progress)
        frame.flutter = max(frame.flutter, BirdCurve.bump(since, start: 0.3, length: 0.36))
        frame.blink = max(frame.blink, BirdCurve.bump(since, start: 0.42, length: 0.17))
    }
}
