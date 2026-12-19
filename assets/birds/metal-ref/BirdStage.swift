import CooeeCore
import MetalKit
import SwiftUI

private struct BirdFeltKey: EnvironmentKey {
    fileprivate static var defaultValue: (@MainActor (BirdLook, BirdTouch) -> Void)? { nil }
}

@MainActor
internal struct BirdTapThrough {
    internal let fire: () -> Void
}

private struct BirdTapThroughKey: EnvironmentKey {
    fileprivate static var defaultValue: BirdTapThrough? { nil }
}

extension EnvironmentValues {
    /// Callback fired when a user pokes or pets a live bird anywhere in the app.
    public var birdFelt: (@MainActor (BirdLook, BirdTouch) -> Void)? {
        get { self[BirdFeltKey.self] }
        set { self[BirdFeltKey.self] = newValue }
    }

    internal var birdTapThrough: BirdTapThrough? {
        get { self[BirdTapThroughKey.self] }
        set { self[BirdTapThroughKey.self] = newValue }
    }
}

internal struct BirdPassButtonStyle: PrimitiveButtonStyle {
    internal func makeBody(configuration: Configuration) -> some View {
        BirdPassButton(configuration: configuration)
    }
}

private struct BirdPassButton: View {
    @Environment(\.isEnabled) private var enabled
    fileprivate let configuration: PrimitiveButtonStyleConfiguration

    fileprivate var body: some View {
        let tap = enabled ? BirdTapThrough { configuration.trigger() } : nil
        Button(action: configuration.trigger) {
            configuration.label.environment(\.birdTapThrough, tap)
        }
        .buttonStyle(.plain)
    }
}

internal struct StillArrival: Equatable, Sendable {
    internal var settled = false
    internal var departed = false
    internal var hatched = false

    internal func showsBall(for arrival: BirdArrival, still: Bool) -> Bool {
        switch arrival {
        case .here, .hatching: false
        case .loading: true
        case .arriving: !still && !settled
        case .leaving: still || departed
        }
    }

    internal func opacity(for arrival: BirdArrival, still: Bool) -> Double {
        if arrival == .hatching { return still || hatched ? 1 : 0 }
        return arrival == .leaving && (still || departed) ? 0 : 1
    }

    internal mutating func sync(_ arrival: BirdArrival, still: Bool) {
        guard !still else { return }
        settled = arrival == .arriving
        departed = arrival == .leaving
        hatched = arrival == .hatching
    }
}

internal struct BirdStage: View {
    @Environment(\.look) private var look
    @Environment(\.birdFelt) private var birdFelt
    @Environment(\.birdTapThrough) private var tapThrough
    @State private var box = StageBox()
    @State private var stroke: (at: Date, point: CGPoint)?
    @State private var visible = false
    @State private var arrival = StillArrival()
    internal let birds: [StagedBird]
    internal var fps = 30
    internal var reach = BirdReach.pet
    internal var poked: () -> Void = {}

    internal var body: some View {
        GeometryReader { space in
            ZStack {
                stage.allowsHitTesting(false)
                Color.clear
            }
            .contentShape(Rectangle())
            .onContinuousHover { phase in
                guard case .active(let point) = phase else { return noticed(nil, in: space.size) }
                noticed(point, in: space.size)
            }
        }
        .contentShape(Rectangle())
        .simultaneousGesture(
            TapGesture().onEnded {
                felt(.poke)
                tapThrough?.fire()
            }
        )
        .gesture(petting, including: reach == .pet ? .all : .subviews)
        .allowsHitTesting(reach != .none && birds.first?.arrival != .leaving)
        .onAppear { visible = true }
        .onDisappear { visible = false }
        .accessibilityLabel(birds.first.map { "\($0.look.label), pet or poke" } ?? "")
    }

    @ViewBuilder private var stage: some View {
        if let bird = birds.first, !look.still, look.calm != .reduceMotion || bird.arrival == .here {
            let (dark, calm) = (look.palette.dark, look.calm)
            MetalSurface(fps: min(fps, calm.fps(visible: visible))) { view, time in
                box.draw(birds, dark: dark, calm: calm, in: view, at: time)
            }
        } else if let bird = birds.first {
            still(bird)
        }
    }

    private func still(_ bird: StagedBird) -> some View {
        let ball = arrival.showsBall(for: bird.arrival, still: look.still)
        let opacity = arrival.opacity(for: bird.arrival, still: look.still)
        let source: PictureSource =
            ball ? .ball(bird.look, dark: look.palette.dark) : .bird(bird.look, bird.shown, dark: look.palette.dark)
        return ZStack {
            Decoded(source: source) {
                Image(decorative: $0, scale: 1).resizable().interpolation(.high).scaledToFit()
            } waiting: {
                Color.clear
            }
            .id(source.key).transition(.opacity)
        }
        .opacity(opacity)
        .animation(.easeInOut(duration: 0.15), value: source.key)
        .animation(.easeInOut(duration: bird.arrival == .hatching ? 0.6 : 0.15), value: opacity)
        .onAppear { arrival.sync(bird.arrival, still: look.still) }
        .onDisappear { arrival = StillArrival() }
        .onChange(of: bird.arrival) { _, now in arrival.sync(now, still: look.still) }
    }

    private var petting: some Gesture {
        LongPressGesture(minimumDuration: 0.25).sequenced(before: DragGesture(minimumDistance: 0))
            .onChanged { value in
                guard case .second(true, let drag) = value else { return }
                guard let last = stroke else {
                    stroke = (.now, drag?.location ?? .zero)
                    return felt(.petBegan)
                }
                let point = drag?.location ?? last.point
                let seconds = Date.now.timeIntervalSince(last.at)
                guard seconds >= 0.1 else { return }
                let speed = hypot(point.x - last.point.x, point.y - last.point.y) / seconds / 400
                stroke = (.now, point)
                felt(.pet(Float(min(speed, 1))))
            }
            .onEnded { _ in
                if stroke != nil { felt(.petEnded) }
                stroke = nil
            }
    }

    private func noticed(_ point: CGPoint?, in size: CGSize) {
        guard let bird = birds.first else { return }
        let half = max(min(size.width, size.height) / 2, 1)
        let local = point.map { SIMD2(Float(($0.x - size.width / 2) / half), Float((size.height / 2 - $0.y) / half)) }
        box.notice(local, bird: bird.id)
    }

    private func felt(_ felt: BirdTouch) {
        guard let bird = birds.first, bird.arrival != .leaving else { return }
        box.touch(felt, bird: bird.id)
        birdFelt?(bird.look, felt)
        if felt == .poke { poked() }
    }
}

@MainActor
private final class StageBox {
    private var scene: StageScene?
    private var time: Float = 0

    fileprivate func draw(_ birds: [StagedBird], dark: Bool, calm: Calm, in view: MTKView, at time: Float) {
        guard let bird = birds.first else { return }
        self.time = time
        var scene =
            scene.flatMap { $0.ids == birds.map(\.id) ? $0 : nil }
            ?? StageScene(birds: birds, seed: UInt64.random(in: 0...UInt64.max))
        scene.update(birds, at: time)
        scene.step(to: time)
        self.scene = scene
        guard let frame = scene.frame(bird.id, at: time, hour: Drift.hour(.now, .current)) else { return }
        MetalCore.shared?.draw(bird.look, calm.keep(frame), dark: dark, in: view)
    }

    fileprivate func touch(_ touch: BirdTouch, bird: String) { scene?.touch(touch, bird: bird, at: time) }

    fileprivate func notice(_ point: SIMD2<Float>?, bird: String) { scene?.notice(point, bird: bird, at: time) }
}
