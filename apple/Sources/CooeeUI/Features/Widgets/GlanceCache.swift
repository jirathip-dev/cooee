// Shared App Group cache (`group.com.jirathip.cooee/glance.json`) written by the app and read by
// Home/Lock widgets, Live Activities, App Intents, and the Share Extension.
import CooeeFFI
import Foundation

/// Codable representation of a persona's bird so extensions render without live FFI calls.
public struct CachedBird: Codable, Sendable, Hashable {
    public var species: String
    public var colorway: UInt8

    public init(species: String = "galah", colorway: UInt8 = 0) {
        self.species = species
        self.colorway = colorway
    }

    public init(_ bird: PersonaBird) {
        self.species = "\(bird.species)"
        self.colorway = bird.colorway
    }

    public var personaBird: PersonaBird {
        let kind: BirdSpecies =
            switch species.lowercased() {
            case "budgie": .budgie
            case "cockatoo": .cockatoo
            case "wren": .wren
            case "kookaburra": .kookaburra
            case "magpie": .magpie
            case "rosella": .rosella
            case "lorikeet": .lorikeet
            default: .galah
            }
        return PersonaBird(species: kind, colorway: colorway)
    }
}

/// A persona cached in the App Group container for widgets, intents and the share sheet.
public struct CachedPersona: Codable, Sendable, Hashable, Identifiable {
    public var id: String
    public var name: String
    public var agent: String
    public var chief: Bool
    public var bird: CachedBird

    public init(
        id: String, name: String, agent: String = "", chief: Bool = false, bird: CachedBird = CachedBird()
    ) {
        self.id = id
        self.name = name
        self.agent = agent
        self.chief = chief
        self.bird = bird
    }

    public init(_ card: PersonaCard) {
        self.id = card.id
        self.name = card.name
        self.agent = card.agent
        self.chief = card.chief
        self.bird = CachedBird(card.bird)
    }
}

/// One option on a pending approval card.
public struct CachedGlanceOption: Codable, Sendable, Hashable, Identifiable {
    public var id: String
    public var name: String
    public var kind: String

    public init(id: String, name: String, kind: String) {
        self.id = id
        self.name = name
        self.kind = kind
    }

    public init(_ option: GlanceOption) {
        self.id = option.id
        self.name = option.name
        self.kind = option.kind
    }
}

/// An open approval card bound to its `item` id so stale clicks never apply to a later card.
public struct CachedGlanceRequest: Codable, Sendable, Hashable {
    public var item: UInt64
    public var tool: String
    public var options: [CachedGlanceOption]

    public init(item: UInt64, tool: String, options: [CachedGlanceOption]) {
        self.item = item
        self.tool = tool
        self.options = options
    }

    public init(_ pending: GlancePending) {
        self.item = pending.item
        self.tool = pending.tool
        self.options = pending.options.map(CachedGlanceOption.init)
    }
}

/// One row of `GET /glance`: a thread that needs you or is running.
public struct CachedGlanceRow: Codable, Sendable, Hashable, Identifiable {
    public var thread: String
    public var title: String
    public var persona: String
    public var name: String
    public var line: String
    public var since: UInt64
    public var request: CachedGlanceRequest?
    public var tools: UInt32?

    public var id: String { thread }

    public init(
        thread: String, title: String, persona: String, name: String, line: String,
        since: UInt64 = 0, request: CachedGlanceRequest? = nil, tools: UInt32? = nil
    ) {
        self.thread = thread
        self.title = title
        self.persona = persona
        self.name = name
        self.line = line
        self.since = since
        self.request = request
        self.tools = tools
    }

    public init(_ item: GlanceItem) {
        self.thread = item.thread
        self.title = item.title
        self.persona = item.persona
        self.name = item.name
        self.line = item.line
        self.since = item.since
        self.request = item.request.map(CachedGlanceRequest.init)
        self.tools = item.tools
    }
}

/// What the widgets show: asks, blocked lanes, and running turns as of `time` (Unix ms).
public struct CachedSnapshot: Codable, Sendable, Hashable {
    private enum CodingKeys: String, CodingKey {
        case time = "at"
        case asks, blocked, running
    }

    public var time: UInt64
    public var asks: [CachedGlanceRow]
    public var blocked: [CachedGlanceRow]
    public var running: [CachedGlanceRow]

    public var needs: [CachedGlanceRow] { asks + blocked }

    public init(
        time: UInt64 = 0, asks: [CachedGlanceRow] = [], blocked: [CachedGlanceRow] = [],
        running: [CachedGlanceRow] = []
    ) {
        self.time = time
        self.asks = asks
        self.blocked = blocked
        self.running = running
    }

    public init(_ overview: GlanceOverview) {
        self.time = overview.at
        self.asks = overview.asks.map(CachedGlanceRow.init)
        self.blocked = overview.blocked.map(CachedGlanceRow.init)
        self.running = overview.running.map(CachedGlanceRow.init)
    }
}

/// The one Live Activity's state pushed by the hub: top ranked thread + `+N` rest count.
public struct ActivityShown: Codable, Sendable, Hashable {
    public var kind: String
    public var thread: String
    public var title: String
    public var persona: String
    public var name: String
    public var line: String
    public var since: UInt64
    public var more: String
    public var tools: Int

    public init(
        kind: String, thread: String, title: String, persona: String, name: String,
        line: String, since: UInt64 = 0, more: String = "", tools: Int = 0
    ) {
        self.kind = kind
        self.thread = thread
        self.title = title
        self.persona = persona
        self.name = name
        self.line = line
        self.since = since
        self.more = more
        self.tools = tools
    }
}

/// The App Group snapshot written by the app and read by widgets, App Intents and the share extension.
public struct GlanceCache: Codable, Sendable, Equatable {
    public static let group = "group.com.jirathip.cooee"

    public var glance: CachedSnapshot
    public var personas: [CachedPersona]
    public var threads: [CachedGlanceRow]
    public var host: String

    public init(
        glance: CachedSnapshot = CachedSnapshot(),
        personas: [CachedPersona] = [],
        threads: [CachedGlanceRow] = [],
        host: String = ""
    ) {
        self.glance = glance
        self.personas = personas
        self.threads = threads
        self.host = host
    }

    /// `persona`'s latest thread.
    public func latest(of persona: String) -> CachedGlanceRow? {
        threads.filter { $0.persona == persona }.max { $0.since < $1.since }
    }

    /// Where a send to `persona` lands: the named thread, else its latest, else `nil` for a new chat. A named thread
    /// that is gone or another bot's is refused, so a message never reaches a bot that wasn't named.
    public func place(of persona: String, named thread: String?) throws -> CachedGlanceRow? {
        guard let thread else { return latest(of: persona) }
        guard let row = threads.first(where: { $0.thread == thread }) else { throw SurfaceError.goneChat }
        guard row.persona == persona else { throw SurfaceError.otherBot }
        return row
    }

    /// Personas ordered for the share sheet: those with a chat newest first, then the rest in order.
    public var shareOrder: [CachedPersona] {
        let latestAt = { (persona: CachedPersona) in self.latest(of: persona.id)?.since }
        let chatted = personas.filter { latestAt($0) != nil }
            .sorted { (latestAt($0) ?? 0) > (latestAt($1) ?? 0) }
        return chatted + personas.filter { latestAt($0) == nil }
    }

    /// The age line: `as of 9:41 · host-a`.
    public func asOf(_ calendar: Calendar = .current) -> String {
        let date = Date(timeIntervalSince1970: Double(glance.time) / 1000)
        let parts = calendar.dateComponents([.hour, .minute], from: date)
        let clock = String(format: "%d:%02d", parts.hour ?? 0, parts.minute ?? 0)
        return host.isEmpty ? "as of \(clock)" : "as of \(clock) · \(host)"
    }

    public static var sharedFolder: URL? {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
    }

    public static func file(in folder: URL?) -> URL? { folder?.appendingPathComponent("glance.json") }

    public static func read(_ file: URL?) -> GlanceCache? {
        file.flatMap { try? Data(contentsOf: $0) }.flatMap { try? JSONDecoder().decode(Self.self, from: $0) }
    }

    public func write(_ file: URL?) throws {
        guard let file else { return }
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONEncoder().encode(self).write(to: file, options: .atomic)
    }

    public static func readShared() -> GlanceCache? { read(file(in: sharedFolder)) }
}

/// Formats elapsed durations between two Unix-millisecond timestamps (`2:14` running, `12m` waiting).
public enum Since {
    public static func clock(_ since: UInt64, _ now: UInt64) -> String {
        let seconds = now > since ? (now - since) / 1000 : 0
        return String(format: "%d:%02d", seconds / 60, seconds % 60)
    }

    public static func wait(_ since: UInt64, _ now: UInt64) -> String {
        let minutes = now > since ? (now - since) / 60_000 : 0
        return minutes < 60 ? "\(minutes)m" : "\(minutes / 60)h"
    }
}
