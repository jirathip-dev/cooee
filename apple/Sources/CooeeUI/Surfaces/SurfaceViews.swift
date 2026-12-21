// Shared views and view-models for Live Activities, Dynamic Island, Widgets, and the Mac Notch Island.
import AppIntents
import CooeeFFI
import SwiftUI

/// One line of a widget: a thread or lane that needs you or runs; a tap opens `thread`.
public struct SurfaceRow: Identifiable, Sendable {
    public let thread: String
    public let bird: PersonaBird
    public let name: String
    public let mood: BirdMood
    public let isAlert: Bool
    public let title: String
    public let detail: String
    public let trailing: String

    public var id: String { thread }
    public var url: URL { SurfaceRoute.thread(thread).url }

    public init(
        thread: String, bird: PersonaBird, name: String, mood: BirdMood, isAlert: Bool,
        title: String, detail: String, trailing: String
    ) {
        self.thread = thread
        self.bird = bird
        self.name = name
        self.mood = mood
        self.isAlert = isAlert
        self.title = title
        self.detail = detail
        self.trailing = trailing
    }

    public static func url(_ thread: String) -> URL { SurfaceRoute.thread(thread).url }
}

/// The one Live Activity or Notch Island card as drawn.
public struct SurfaceActivity: Sendable {
    public let thread: String
    public let personaId: String
    public let bird: PersonaBird
    public let name: String
    public let mood: BirdMood
    public let isAlert: Bool
    public let isDone: Bool
    public let headline: String
    public let place: String
    public let clock: String
    public let line: String
    public let foot: String
    public let more: String
    public let tools: Int
    public var start: Date?

    public var asks: Bool { mood == .needsYou }
    public var running: Bool { mood == .working }

    public init(
        thread: String, personaId: String = "", bird: PersonaBird, name: String, mood: BirdMood,
        isAlert: Bool = false, isDone: Bool = false, headline: String, place: String, clock: String,
        line: String, foot: String, more: String = "", tools: Int = 0, start: Date? = nil
    ) {
        self.thread = thread
        self.personaId = personaId
        self.bird = bird
        self.name = name
        self.mood = mood
        self.isAlert = isAlert
        self.isDone = isDone
        self.headline = headline
        self.place = place
        self.clock = clock
        self.line = line
        self.foot = foot
        self.more = more
        self.tools = tools
        self.start = start
    }

    /// Maps the hub's pushed Live Activity state at `now` (Unix milliseconds).
    public init(_ shown: ActivityShown, personas: [CachedPersona], now: UInt64) {
        let bird = Self.bird(for: shown.persona, in: personas)
        let mood: BirdMood =
            switch shown.kind {
            case "ask": .needsYou
            case "failed": .needsYou
            case "running": .working
            default: .idle
            }
        let isAlert = shown.kind == "ask" || shown.kind == "failed"
        let isDone = shown.kind != "ask" && shown.kind != "failed" && shown.kind != "running"
        let (headline, foot): (String, String) =
            switch shown.kind {
            case "ask": ("\(shown.name) asks you", "Tap to open the ask")
            case "failed": ("\(shown.name) failed", "Tap to open")
            case "running": (shown.name, "working · \(shown.tools) tools")
            default: (shown.name, "replied")
            }
        let clock = shown.kind == "running" ? Since.clock(shown.since, now) : Since.wait(shown.since, now)
        self.init(
            thread: shown.thread, personaId: shown.persona, bird: bird, name: shown.name, mood: mood,
            isAlert: isAlert, isDone: isDone, headline: headline, place: shown.title, clock: clock,
            line: shown.line, foot: foot, more: shown.more, tools: shown.tools,
            start: shown.since > 0 ? Date(timeIntervalSince1970: Double(shown.since) / 1000) : nil
        )
    }

    /// Maps one glance row into a Mac notch island card (`asks` or `running`) at `now` (Unix ms).
    public init(_ row: CachedGlanceRow, asks: Bool, personas: [CachedPersona], now: UInt64) {
        let bird = Self.bird(for: row.persona, in: personas)
        self.init(
            thread: row.thread, personaId: row.persona, bird: bird, name: row.name,
            mood: asks ? .needsYou : .working, isAlert: asks, isDone: false,
            headline: asks ? "\(row.name) asks" : row.name, place: row.title,
            clock: asks ? Since.wait(row.since, now) : Since.clock(row.since, now),
            line: row.line, foot: asks ? "Click to open the ask" : "working",
            more: "", tools: Int(row.tools ?? 0),
            start: asks || row.since == 0 ? nil : Date(timeIntervalSince1970: Double(row.since) / 1000)
        )
    }

    internal static func bird(for personaId: String, in personas: [CachedPersona]) -> PersonaBird {
        if let found = personas.first(where: { $0.id == personaId }) {
            return found.bird.personaBird
        }
        return PersonaBird(species: .galah, colorway: 0)
    }
}

/// What Home & Lock Screen widgets draw: Needs you over Running, with counts and age.
public struct SurfaceGlance: Sendable {
    public let needs: [SurfaceRow]
    public let running: [SurfaceRow]
    public let counts: String
    public let rest: String
    public let asOf: String

    public var top: SurfaceRow? { needs.first }

    public init(needs: [SurfaceRow], running: [SurfaceRow], counts: String, rest: String, asOf: String) {
        self.needs = needs
        self.running = running
        self.counts = counts
        self.rest = rest
        self.asOf = asOf
    }

    public init(_ cache: GlanceCache, now: UInt64) {
        let glance = cache.glance
        let asks = glance.asks.map { row in
            SurfaceRow(
                thread: row.thread, bird: SurfaceActivity.bird(for: row.persona, in: cache.personas),
                name: row.name, mood: .needsYou, isAlert: true,
                title: "\(row.name) asks", detail: row.line, trailing: "ask")
        }
        let blocked = glance.blocked.map { row in
            SurfaceRow(
                thread: row.thread, bird: SurfaceActivity.bird(for: row.persona, in: cache.personas),
                name: row.name, mood: .needsYou, isAlert: true,
                title: row.title, detail: "blocked: \(row.line)", trailing: "blocked")
        }
        let running = glance.running.map { row in
            SurfaceRow(
                thread: row.thread, bird: SurfaceActivity.bird(for: row.persona, in: cache.personas),
                name: row.name, mood: .working, isAlert: false,
                title: row.name, detail: row.title, trailing: Since.clock(row.since, now))
        }
        let counts = Self.counted([
            (glance.asks.count, ("ask", "asks")),
            (glance.blocked.count, ("blocked", "blocked")),
        ])
        let restParts = Self.counted([(max(0, glance.running.count - 2), ("turn", "turns"))])
        self.init(
            needs: asks + blocked, running: running, counts: counts,
            rest: restParts.isEmpty ? "" : "+" + restParts, asOf: cache.asOf())
    }

    private static func counted(_ parts: [(count: Int, words: (one: String, many: String))]) -> String {
        parts.filter { $0.count > 0 }
            .map { "\($0.count) \($0.count == 1 ? $0.words.one : $0.words.many)" }
            .joined(separator: " · ")
    }
}

internal struct IslandLook: ViewModifier {
    @Environment(\.look) private var look

    internal func body(content: Content) -> some View {
        var dark = look
        dark.palette = .cooeeDark
        dark.still = true
        return content
            .environment(\.look, dark)
            .environment(\.colorScheme, .dark)
            .foregroundStyle(Palette.cooeeDark.foreground)
    }
}

private struct SurfaceLookModifier: ViewModifier {
    @Environment(\.colorScheme) private var scheme

    fileprivate func body(content: Content) -> some View {
        content.environment(\.look, Look(palette: .cooee(scheme), still: true))
    }
}

extension View {
    /// Applies the still Cooee palette for widgets, Live Activities and Siri snippets.
    public func surfaceLook() -> some View { modifier(SurfaceLookModifier()) }
}

internal struct Kicker: View {
    @Environment(\.look) private var look
    internal let text: String
    internal var tint: Color?

    internal var body: some View {
        Text(text.uppercased()).ui(11, .bold, look).foregroundStyle(tint ?? look.palette.mute).tracking(0.6)
    }
}

internal struct StopButton: View {
    @Environment(\.look) private var look
    internal let thread: String

    internal var body: some View {
        let red = look.palette.red
        Button(intent: StopTurnIntent(thread: thread)) {
            HStack(spacing: 5) {
                Image(systemName: "stop.fill").font(.system(size: 10))
                Text("Stop")
            }
            .fixedSize()
            .ui(13, .semibold, look)
            .foregroundStyle(red)
            .padding(.horizontal, 10)
            .frame(height: 28)
            .background(red.opacity(0.16), in: .capsule)
        }
        .buttonStyle(.plain)
    }
}

internal struct CountPill: View {
    @Environment(\.look) private var look
    internal let text: String

    internal var body: some View {
        Text(text).ui(12, .semibold, look).foregroundStyle(look.palette.mute)
            .padding(.horizontal, 8).frame(height: 22)
            .background(look.palette.edge.opacity(0.35), in: .capsule)
    }
}

internal struct StateMark: View {
    @Environment(\.look) private var look
    internal let isAlert: Bool
    internal let isRunning: Bool

    internal var body: some View {
        let palette = look.palette
        let color = isAlert ? palette.red : isRunning ? palette.cyan : palette.green
        Circle().fill(color).frame(width: 8, height: 8)
    }
}

internal struct ClockText: View {
    internal let activity: SurfaceActivity

    internal var body: some View {
        if activity.running, let start = activity.start {
            Text(timerInterval: start...Date.distantFuture, countsDown: false)
        } else {
            Text(activity.clock)
        }
    }
}

