// Mac notch island views (`docs/design/notch-island/README.md`): pure #000 flared pill, compact wings
// (overlapping bird flock left, clock/`ask` right), external-display notchless bar, and expanded two-tab cards.
import CooeeFFI
import SwiftUI

/// Hardware notch dimensions on a 1440-pt MacBook display and the notchless menu bar height.
public enum NotchMetrics {
    public static let width: CGFloat = 184
    public static let height: CGFloat = 32
    public static let barHeight: CGFloat = 24
    public static let flare: CGFloat = 6
    public static let wing: CGFloat = 52
    public static let expanded: CGFloat = 380
}

internal struct NotchOutline: Shape {
    var radius: CGFloat
    var flare: CGFloat = NotchMetrics.flare

    func path(in rect: CGRect) -> Path {
        let (w, h, f, r) = (rect.width, rect.height, flare, radius)
        var path = Path()
        path.move(to: .zero)
        path.addQuadCurve(to: CGPoint(x: f, y: f), control: CGPoint(x: f, y: 0))
        path.addLine(to: CGPoint(x: f, y: h - r))
        path.addQuadCurve(to: CGPoint(x: f + r, y: h), control: CGPoint(x: f, y: h))
        path.addLine(to: CGPoint(x: w - f - r, y: h))
        path.addQuadCurve(to: CGPoint(x: w - f, y: h - r), control: CGPoint(x: w - f, y: h))
        path.addLine(to: CGPoint(x: w - f, y: f))
        path.addQuadCurve(to: CGPoint(x: w, y: 0), control: CGPoint(x: w - f, y: 0))
        path.closeSubpath()
        return path
    }
}

internal struct NotchPill<Content: View>: View {
    private let radius: CGFloat
    private let content: Content

    init(radius: CGFloat, @ViewBuilder content: () -> Content) {
        self.radius = radius
        self.content = content()
    }

    var body: some View {
        content
            .padding(.horizontal, NotchMetrics.flare)
            .background(.black, in: NotchOutline(radius: radius))
            .environment(\.colorScheme, .dark)
    }
}

internal struct IslandCard<Content: View>: View {
    private let content: Content

    init(@ViewBuilder content: () -> Content) { self.content = content() }

    var body: some View {
        content
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Palette.cooeeDark.background, in: .rect(cornerRadius: 18))
    }
}

internal struct BirdFlock: View {
    let birds: [(bird: PersonaBird, mood: BirdMood)]
    var size: CGFloat = 24

    var body: some View {
        HStack(spacing: -size * 0.3) {
            ForEach(Array(birds.prefix(3).enumerated()), id: \.offset) { index, item in
                BirdView(bird: item.bird, mood: item.mood, size: size)
                    .zIndex(Double(3 - index))
            }
        }
        .modifier(IslandLook())
    }
}

internal struct CompactNotchView: View {
    let birds: [(bird: PersonaBird, mood: BirdMood)]
    let top: SurfaceActivity
    let notch: CGFloat

    var body: some View {
        NotchPill(radius: 10) {
            HStack(spacing: 0) {
                BirdFlock(birds: birds).frame(width: NotchMetrics.wing, alignment: .leading)
                Spacer().frame(width: notch)
                IslandTrailing(top).frame(width: NotchMetrics.wing, alignment: .trailing)
            }
            .padding(.horizontal, 10)
            .frame(height: NotchMetrics.height)
        }
    }
}

internal struct NotchlessBarView: View {
    @Environment(\.look) private var look
    let top: SurfaceActivity
    let extraCount: Int

    var body: some View {
        NotchPill(radius: 8) {
            HStack(spacing: 8) {
                BirdView(bird: top.bird, mood: top.mood, size: 18)
                Text(top.headline).ui(12, .semibold, look)
                IslandTrailing(top)
                if extraCount > 0 {
                    Text("+\(extraCount)").ui(11, .semibold, look).foregroundStyle(Palette.cooeeDark.mute)
                }
            }
            .padding(.horizontal, 12)
            .frame(height: NotchMetrics.barHeight)
            .modifier(IslandLook())
        }
    }
}

/// Top-level Mac Notch Island SwiftUI view observing `NotchIslandModel`.
public struct NotchIslandView: View {
    @Bindable private var model: NotchIslandModel
    private let notch: CGFloat?
    private let onFrame: (CGRect) -> Void
    private let onFront: (String) -> Void

    public init(
        model: NotchIslandModel,
        notch: CGFloat?,
        onFrame: @escaping (CGRect) -> Void = { _ in },
        onFront: @escaping (String) -> Void = { _ in }
    ) {
        self.model = model
        self.notch = notch
        self.onFrame = onFrame
        self.onFront = onFront
    }

    public var body: some View {
        let shown = IslandShown(glance: model.glance, personas: model.personas)
        Group {
            if let top = shown.top {
                switch model.machine.phase {
                case .hidden:
                    EmptyView()
                case .compact:
                    compactView(shown, top)
                case .expanded:
                    expandedView(shown, top)
                }
            }
        }
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { onFrame($0) }
    }

    @ViewBuilder private func compactView(_ shown: IslandShown, _ top: SurfaceActivity) -> some View {
        if let notch {
            CompactNotchView(birds: shown.birds, top: top, notch: notch)
        } else {
            NotchlessBarView(top: top, extraCount: max(0, shown.asks.count + shown.running.count - 1))
        }
    }

    private func expandedView(_ shown: IslandShown, _ top: SurfaceActivity) -> some View {
        let counts: [IslandTab: Int] = [.needs: shown.asks.count, .running: shown.running.count]
        return NotchPill(radius: 26) {
            VStack(spacing: 10) {
                HStack {
                    BirdFlock(birds: shown.birds)
                    Spacer()
                    IslandTrailing(top)
                }
                .padding(.horizontal, 10)
                .frame(height: NotchMetrics.height)

                IslandTabsView(tab: model.shownTab, counts: counts) { model.pick($0) }

                VStack(spacing: 8) {
                    if model.shownTab == .needs {
                        needsCards(shown)
                    } else {
                        runningCards(shown)
                    }
                }
            }
            .padding(.horizontal, 10)
            .padding(.bottom, 12)
            .frame(width: NotchMetrics.expanded - 2 * NotchMetrics.flare)
            .modifier(IslandLook())
        }
    }

    @ViewBuilder private func needsCards(_ shown: IslandShown) -> some View {
        ForEach(shown.asks, id: \.activity.thread) { ask in
            if let request = ask.request {
                IslandRequestCard(
                    activity: ask.activity,
                    request: request,
                    enabled: model.armed && !model.answering.contains(request.item)
                ) { optionId in
                    Task { await model.answer(thread: ask.activity.thread, item: request.item, option: optionId) }
                }
                .id("\(ask.activity.thread)-\(request.item)")
            } else {
                IslandRunningRow(activity: ask.activity) { open(ask.activity.thread) }
            }
        }
    }

    @ViewBuilder private func runningCards(_ shown: IslandShown) -> some View {
        if let first = shown.running.first {
            IslandCard { IslandExpanded(first) }
                .contentShape(.rect)
                .onTapGesture { open(first.thread) }
            ForEach(shown.running.dropFirst(), id: \.thread) { item in
                IslandRunningRow(activity: item) { open(item.thread) }
            }
        }
    }

    private func open(_ thread: String) {
        model.open(thread)
        onFront(thread)
    }
}

internal struct IslandShown {
    let asks: [(activity: SurfaceActivity, request: CachedGlanceRequest?)]
    let running: [SurfaceActivity]

    var top: SurfaceActivity? { asks.first?.activity ?? running.first }

    var birds: [(bird: PersonaBird, mood: BirdMood)] {
        let all = asks.map(\.activity) + running
        var seen: Set<String> = []
        return all.compactMap { act in
            let key = act.personaId.isEmpty ? act.name : act.personaId
            guard seen.insert(key).inserted else { return nil }
            return (act.bird, act.mood)
        }
    }

    init(glance: CachedSnapshot, personas: [CachedPersona]) {
        asks = glance.asks.map {
            (SurfaceActivity($0, asks: true, personas: personas, now: glance.time), $0.request)
        }
        running = glance.running.map {
            SurfaceActivity($0, asks: false, personas: personas, now: glance.time)
        }
    }
}

