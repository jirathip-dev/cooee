// The app (`@Observable`): the server it talks to, Sessions kept fresh by the home stream, the open chat, and the
// look.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class AppModel {
    public internal(set) var sessions = Sessions(pinned: [], rows: [], personas: [])
    public var chat: ChatModel?
    public var mode: LookMode
    public var problem: String?
    public internal(set) var connection = ConnectionState.live

    @ObservationIgnored internal let service: ChatService?
    @ObservationIgnored private var subscription: Subscription?
    @ObservationIgnored private var listening: Task<Void, Never>?

    /// Whether the app is connected to a server (or running in `-fixtures` demo mode).
    public var isPaired: Bool { service != nil }

    public init(service: ChatService?, mode: LookMode = .modern, problem: String? = nil) {
        self.service = service
        self.mode = mode
        self.problem = problem
    }

    /// Creates the app model for launch: `-fixtures` uses demo data, a configured server connects via `CooeeClient`
    /// (surfacing any setup error instead of silently hiding it), and an unpaired app stays unpaired with no fake data.
    public static func launch(
        arguments: [String],
        environment: [String: String],
        savedURL: String?,
        savedToken: String?,
        device: String
    ) -> AppModel {
        let mode = flag("-look", in: arguments).flatMap(LookMode.init(rawValue:)) ?? .modern
        if arguments.contains("-fixtures") {
            return AppModel(service: FixtureService(), mode: mode)
        }
        guard let url = environment["COOEE_SERVER"] ?? savedURL, !url.isEmpty else {
            return AppModel(service: nil, mode: mode)
        }
        let token = environment["COOEE_TOKEN"] ?? savedToken
        do {
            let client = try CooeeClient(server: Server(url: url, token: token), device: device, retryMs: 2000)
            return AppModel(service: client, mode: mode)
        } catch {
            return AppModel(service: nil, mode: mode, problem: "Couldn't connect to \(url): \(error.localizedDescription)")
        }
    }

    internal static func flag(_ name: String, in arguments: [String]) -> String? {
        arguments.firstIndex(of: name).flatMap { arguments.indices.contains($0 + 1) ? arguments[$0 + 1] : nil }
    }

    /// Loads Sessions and reloads them whenever the home stream says a row changed.
    public func start() async {
        await refresh()
        guard let service, subscription == nil else { return }
        let ear = Ear()
        subscription = try? service.homeChanges(listener: ear)
        listening = Task { [weak self] in
            for await heard in ear.stream { await self?.hear(heard) }
        }
    }

    private func hear(_ heard: Heard) async {
        switch heard {
        case .event: await refresh()
        case .connection(let state): connection = state
        case .end: break
        }
    }

    public func refresh() async {
        guard let service else { return }
        do {
            sessions = try await service.sessions()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Opens `row`'s chat.
    public func open(_ row: SessionRow) {
        chat?.close()
        let persona = sessions.personas.first { $0.id == row.persona }
        chat = ChatModel(id: row.id, title: row.title, persona: persona, service: service)
    }

    /// Opens a pinned bird's newest chat, or a new one with it.
    public func open(_ bird: PinnedBird) {
        if let row = sessions.rows.first(where: { $0.persona == bird.persona.id }) {
            open(row)
        } else {
            newChat = bird.persona
        }
    }

    /// The persona a new chat is being started with (its first message goes in the composer).
    public var newChat: PersonaCard?

    /// Starts a chat with `persona` saying `text`, and opens it. Returns whether the chat started.
    @discardableResult
    public func start(with persona: PersonaCard, saying text: String) async -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let service, !trimmed.isEmpty else { return false }
        do {
            let id = try await service.start(
                persona: persona.id, agent: persona.agent, text: trimmed, randomId: randomID(), files: [])
            problem = nil
            newChat = nil
            await refresh()
            chat?.close()
            chat = ChatModel(id: id, title: persona.name, persona: persona, service: service)
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }
}
