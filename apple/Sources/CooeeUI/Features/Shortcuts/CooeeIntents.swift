// Siri & Shortcuts App Intents (`docs/design`): entities over App Group `GlanceCache`,
// Action button ("What needs me"), Start Chat, Tell a Persona (with confirmation snippet), Call, Open Thread.
import AppIntents
import CooeeFFI
import Foundation

/// A persona exposed to Siri & Shortcuts from the App Group cache.
public struct PersonaEntity: AppEntity {
    public static let typeDisplayRepresentation: TypeDisplayRepresentation = "Persona"
    public static let defaultQuery = PersonaQuery()

    public let id: String
    public let name: String

    public var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(name)") }

    public init(id: String, name: String) {
        self.id = id
        self.name = name
    }
}

public struct PersonaQuery: EntityStringQuery {
    public init() {}

    private var all: [PersonaEntity] {
        (SurfaceRuntime.shared.cached()?.personas ?? []).map { PersonaEntity(id: $0.id, name: $0.name) }
    }

    public func entities(for identifiers: [String]) async throws -> [PersonaEntity] {
        all.filter { identifiers.contains($0.id) }
    }

    public func entities(matching string: String) async throws -> [PersonaEntity] {
        all.filter { $0.name.localizedCaseInsensitiveContains(string) }
    }

    public func suggestedEntities() async throws -> [PersonaEntity] { all }
}

/// A thread exposed to Siri & Shortcuts from the App Group cache.
public struct ThreadEntity: AppEntity {
    public static let typeDisplayRepresentation: TypeDisplayRepresentation = "Thread"
    public static let defaultQuery = ThreadQuery()

    public let id: String
    public let title: String
    public let persona: String

    public var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(title)") }

    public init(id: String, title: String, persona: String) {
        self.id = id
        self.title = title
        self.persona = persona
    }

    public init(_ row: CachedGlanceRow) {
        self.id = row.thread
        self.title = row.title
        self.persona = row.persona
    }
}

public struct ThreadQuery: EntityStringQuery {
    public init() {}

    private var all: [ThreadEntity] {
        (SurfaceRuntime.shared.cached()?.threads ?? []).map(ThreadEntity.init)
    }

    public func entities(for identifiers: [String]) async throws -> [ThreadEntity] {
        all.filter { identifiers.contains($0.id) }
    }

    public func entities(matching string: String) async throws -> [ThreadEntity] {
        all.filter { $0.title.localizedCaseInsensitiveContains(string) }
    }

    public func suggestedEntities() async throws -> [ThreadEntity] { all }
}

/// What needs me (Action button default per q1461): opens top ask, else top blocked lane, else Home.
public struct OpenNeedsYouIntent: AppIntent {
    public static let title: LocalizedStringResource = "What needs me"
    public static let openAppWhenRun = true

    public init() {}

    @MainActor
    public func perform() async throws -> some IntentResult {
        if let top = SurfaceRuntime.shared.cached()?.glance.needs.first {
            SurfaceRouter.open(.thread(top.thread))
        }
        return .result()
    }
}

/// Opens a thread or its ask in the app; nothing is approved from outside it (q1310).
public struct OpenAskIntent: AppIntent {
    public static let title: LocalizedStringResource = "Open a thread"
    public static let openAppWhenRun = true

    @Parameter(title: "Thread")
    public var thread: ThreadEntity

    public init() {}

    @MainActor
    public func perform() async throws -> some IntentResult {
        SurfaceRouter.open(.thread(thread.id))
        return .result()
    }
}

/// Starts a new chat with a persona in the app.
public struct StartChatIntent: AppIntent {
    public static let title: LocalizedStringResource = "New chat"
    public static let openAppWhenRun = true

    @Parameter(title: "Persona")
    public var persona: PersonaEntity

    public init() {}

    @MainActor
    public func perform() async throws -> some IntentResult {
        SurfaceRouter.open(.start(persona.id))
        return .result()
    }
}

/// Starts a voice call with a persona in its latest thread ("Call Researcher").
public struct CallPersonaIntent: AppIntent {
    public static let title: LocalizedStringResource = "Call"
    public static let description = IntentDescription("Start a voice call with a persona in its latest thread.")
    public static let openAppWhenRun = true

    @Parameter(title: "Persona")
    public var persona: PersonaEntity

    public init() {}

    @MainActor
    public func perform() async throws -> some IntentResult {
        SurfaceRouter.open(.call(persona.id))
        return .result()
    }
}

/// Dictates a message to a persona: confirms with `SendSnippetView` before sending to the persona's latest thread
/// (or a named thread / new chat).
public struct SendToThreadIntent: AppIntent {
    public static let title: LocalizedStringResource = "Tell a persona"

    @Parameter(title: "Persona")
    public var persona: PersonaEntity

    @Parameter(title: "Message")
    public var text: String

    @Parameter(title: "Thread")
    public var thread: ThreadEntity?

    public init() {}

    public func perform() async throws -> some IntentResult {
        let runtime = SurfaceRuntime.shared
        guard let stored = runtime.server() else { throw SurfaceError.unpaired }
        let cache = runtime.cached()
        let row = try (cache ?? GlanceCache()).place(of: persona.id, named: thread?.id)
        let parts = row.map { [$0.title, $0.thread == thread?.id ? "" : "the latest thread"] } ?? ["a new chat"]
        let place = parts.filter { !$0.isEmpty }.joined(separator: " · ")
        let bird = SurfaceActivity.bird(for: persona.id, in: cache?.personas ?? [])
        let (whoName, words) = (persona.name, text)
        try await requestConfirmation(
            conditions: [],
            actionName: .send,
            dialog: "Send to \(whoName)?",
            showDialogAsPrompt: true
        ) {
            SendSnippetView(bird: bird, personaName: whoName, place: place, text: words)
        }
        let service = try runtime.service(for: stored)
        let cachedPersona = cache?.personas.first { $0.id == persona.id }
        try await Self.deliver(
            service: service, to: row, personaId: persona.id, agent: cachedPersona?.agent ?? "", text: text)
        return .result()
    }

    internal static func deliver(
        service: ChatService, to row: CachedGlanceRow?, personaId: String, agent: String,
        text: String, files: [Attachment] = []
    ) async throws {
        let key = randomID()
        if let row {
            _ = try await service.send(thread: row.thread, text: text, randomId: key, files: files)
        } else {
            _ = try await service.start(persona: personaId, agent: agent, text: text, randomId: key, files: files)
        }
    }
}
