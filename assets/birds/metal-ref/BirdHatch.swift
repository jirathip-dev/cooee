import CooeeCore
import Metal

internal enum Hatch {
    internal static let seconds: Float = 2.5
    internal static let pop: Float = 1.6
    internal static let beats: [(at: Float, beat: HatchBeat)] = [
        (0.15, .wobble), (0.45, .wobble), (0.75, .wobble), (1.0, .crack), (1.2, .crack), (1.4, .crack),
        (pop, .pop), (2.3, .blink),
    ]

    private static let out: Float = 1.95
    private static let shake: Float = 0.35
    private static let sink: Float = 2.2

    internal static func feel(
        _ clock: any _Concurrency.Clock<Duration>, _ felt: @MainActor (HatchBeat) -> Void
    ) async {
        var now: Float = 0
        for (moment, beat) in beats {
            guard (try? await clock.sleep(for: .milliseconds(Int(((moment - now) * 1_000).rounded())))) != nil else {
                return
            }
            now = moment
            await felt(beat)
        }
    }

    internal static func apply(_ time: Float, to frame: inout BirdFrame) {
        let lid = PoseBlend.eased(ramp(time, from: pop, length: 0.45))
        let rise = ramp(time, from: pop, length: out - pop)
        let settle = PoseBlend.eased(ramp(time, from: sink, length: seconds - sink))
        frame.hatch = SIMD4(1, wobble(time), cracked(time), lid)
        frame.shell = SIMD2(ramp(time, from: out, length: shake), settle)
        frame.scale = time < pop ? 0.6 : 0.6 + 0.4 * overshoot(rise)
        frame.lift = time < pop ? -0.05 : (0.22 * PoseBlend.eased(rise) - 0.05 * (1 - rise)) * (1 - settle)
        let shaking = time - out
        if shaking > 0, shaking < shake { frame.spin = 0.4 * sin(2 * .pi * 7 * shaking) * (1 - shaking / shake) }
        frame.flutter = max(frame.flutter, BirdCurve.bump(time, start: out, length: shake))
        frame.blink = max(frame.blink, BirdCurve.bump(time, start: 2.3, length: 0.17))
    }

    private static func wobble(_ time: Float) -> Float {
        beats.reduce(0) { sum, beat in
            let since = time - beat.at
            guard since > 0, since < 0.3, beat.beat != .pop, beat.beat != .blink else { return sum }
            let size: Float = beat.beat == .wobble ? 0.22 : 0.07
            return sum + size * sin(2 * .pi * since / 0.3) * (1 - 0.5 * since / 0.3)
        }
    }

    private static func cracked(_ time: Float) -> Float {
        let cracks = beats.filter { $0.beat == .crack }
        return cracks.reduce(0) { $0 + ramp(time, from: $1.at, length: 0.08) } / Float(cracks.count)
    }

    private static func ramp(_ time: Float, from start: Float, length: Float) -> Float {
        min(max((time - start) / length, 0), 1)
    }

    private static func overshoot(_ share: Float) -> Float {
        1 + 2.7 * pow(share - 1, 3) + 1.7 * pow(share - 1, 2)
    }
}
