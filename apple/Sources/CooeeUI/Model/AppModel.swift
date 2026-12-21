// The app (`@Observable`): the server it talks to, Sessions kept fresh by the home stream, the open chat,
// Wave 7 panels/settings/pairing/terminal state, and the look.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class AppModel {
    public internal(set) var sessions = Sessions(pinned: [], rows: [], personas: [])
    public var chat: ChatModel?
    public var newChat: PersonaCard?
    public var mode: LookMode
    public var appIcon: AppIconChoice = AppIconChoice.load()
    public var notificationsEnabled = true
    public var pushEndpoints: [String] = []
    public var pushStatus: String?
    public var apnsToken: String?
    public var pendingCallPersonaId: String?
    public var problem: String?
    public internal(set) var connection = ConnectionState.live

    // Wave 7 navigation & overlays
    public var showSettings = false
    public var settingsSection: SettingsSection = .look
    public var showPairing = false {
        didSet {
            if showPairing, !oldValue {
                pairingModel?.stop()
                pairingModel = makePairingModel()
            }
        }
    }
    public var showPanel = false
    public var showTerminal = false

    public private(set) var settingsModel: SettingsModel
    public private(set) var terminalModel: TerminalModel
    public private(set) var pairingModel: PairingModel?
    public private(set) var deviceName: String

    @ObservationIgnored internal private(set) var service: ChatService?
    @ObservationIgnored public var pairingTransport: PairingTransport = LivePairingTransport()
    @ObservationIgnored public var onCredentialsChange: ((String?, String?) -> Void)?
    @ObservationIgnored public var onAppIconChange: ((AppIconChoice) -> Void)?
    @ObservationIgnored public var onRequestPushRegistration: (() async -> Void)?
    @ObservationIgnored public var onNotificationsEnabledChange: ((Bool) -> Void)?
    @ObservationIgnored private var subscription: Subscription?
    @ObservationIgnored private var listening: Task<Void, Never>?
    @ObservationIgnored private var serviceGeneration: UInt64 = 0
    @ObservationIgnored private var pendingChat: ChatModel?
    @ObservationIgnored private var panelModels: [String: PersonaPanelModel] = [:]

    /// Whether a server is set up (or `-fixtures` demo mode); not whether it answers.
    public var isPaired: Bool { service != nil }

    /// The Wave 7 service view of `service`, when available.
    public var panelService: PanelService? { service as? PanelService }

    public init(
        service: ChatService?,
        mode: LookMode = .modern,
        problem: String? = nil,
        device: String = "Mac"
    ) {
        self.service = service
        self.mode = mode
        self.problem = problem
        self.deviceName = device
        let panel = service as? PanelService
        self.settingsModel = SettingsModel(service: panel)
        self.terminalModel = TerminalModel(service: panel)
    }

    /// Creates the app model backed by `credentials` (Keychain in the app, in-memory in tests),
    /// persisting future pairing/unpairing changes there.
    public static func launch(
        arguments: [String],
        environment: [String: String],
        credentials: CredentialStore,
        device: String
    ) -> AppModel {
        let saved = credentials.load()
        let model = launch(
            arguments: arguments,
            environment: environment,
            savedURL: saved?.url,
            savedToken: saved?.token,
            device: device
        )
        model.onCredentialsChange = { url, token in
            if let url, let token {
                credentials.save(StoredServer(url: url, token: token))
            } else {
                credentials.clear()
            }
        }
        return model
    }

    /// Creates the app model for launch: `-fixtures` uses demo data, a configured server builds a client for
    /// `CooeeClient` (surfacing any setup error instead of silently hiding it), and an unpaired app stays unpaired.
    public static func launch(
        arguments: [String],
        environment: [String: String],
        savedURL: String?,
        savedToken: String?,
        device: String
    ) -> AppModel {
        let mode = flag("-look", in: arguments).flatMap(LookMode.init(rawValue:)) ?? .modern
        if arguments.contains("-fixtures") {
            return AppModel(service: FixtureService(), mode: mode, device: device)
        }
        let envURL = nonEmpty(environment["COOEE_SERVER"])
        let envToken = nonEmpty(environment["COOEE_TOKEN"])
        let saved = nonEmpty(savedURL)
        guard let url = envURL ?? saved else {
            return AppModel(service: nil, mode: mode, device: device)
        }
        // Only attach a saved token when talking to the saved server it belongs to.
        let token = envToken ?? (saved != nil && url == saved ? nonEmpty(savedToken) : nil)
        do {
            let client = try CooeeClient(server: Server(url: url, token: token), device: device, retryMs: 2000)
            return AppModel(service: client, mode: mode, device: device)
        } catch {
            return AppModel(
                service: nil, mode: mode,
                problem: "That server address isn't valid (\(url)): \(error.localizedDescription)", device: device)
        }
    }

    private static func nonEmpty(_ value: String?) -> String? {
        guard let value, !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        return value
    }

    private static func isUnauthorized(_ error: Error) -> Bool {
        if case let FfiError.Http(status, _) = error, status == 401 { return true }
        return false
    }

    internal static func flag(_ name: String, in arguments: [String]) -> String? {
        arguments.firstIndex(of: name).flatMap { arguments.indices.contains($0 + 1) ? arguments[$0 + 1] : nil }
    }

    /// Switches the app to a freshly paired server and persists its URL & token.
    public func pair(url: String, token: String) {
        do {
            let client = try CooeeClient(server: Server(url: url, token: token), device: deviceName, retryMs: 2000)
            stopHomeStream()
            serviceGeneration &+= 1
            service = client
            sessions = Sessions(pinned: [], rows: [], personas: [])
            settingsModel = SettingsModel(service: client)
            terminalModel = TerminalModel(service: client)
            panelModels.removeAll()
            problem = nil
            showPairing = false
            onCredentialsChange?(url, token)
            Task { await start() }
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Disconnects this device and clears stored credentials.
    public func unpair() {
        stopHomeStream()
        serviceGeneration &+= 1
        chat?.close()
        chat = nil
        pendingChat = nil
        newChat = nil
        showPanel = false
        service = nil
        problem = nil
        sessions = Sessions(pinned: [], rows: [], personas: [])
        settingsModel = SettingsModel(service: nil)
        terminalModel = TerminalModel(service: nil)
        panelModels.removeAll()
        onCredentialsChange?(nil, nil)
    }

    public func openSettings(_ section: SettingsSection = .look) {
        settingsSection = section
        showSettings = true
    }

    /// Returns a cached `PersonaPanelModel` for `personaId` so parent re-renders never recreate it
    /// mid-session while keeping `threadId` current for teach actions.
    public func panelModel(for personaId: String, threadId: String?) -> PersonaPanelModel {
        if let existing = panelModels[personaId] {
            existing.threadId = threadId
            return existing
        }
        let created = PersonaPanelModel(personaId: personaId, threadId: threadId, service: panelService)
        panelModels[personaId] = created
        return created
    }

    public func makePanelModel(for personaId: String, threadId: String?) -> PersonaPanelModel {
        panelModel(for: personaId, threadId: threadId)
    }

    /// Stops and clears the active pairing session once the pairing sheet finishes dismissing.
    public func clearPairingModel() {
        guard !showPairing else { return }
        pairingModel?.stop()
        pairingModel = nil
    }

    private func makePairingModel() -> PairingModel {
        PairingModel(device: deviceName, transport: pairingTransport) { [weak self] url, token in
            self?.pair(url: url, token: token)
        }
    }

    /// Loads Sessions and Settings, then reloads Sessions whenever the home stream reports a change.
    public func start() async {
        guard let captured = service else { return }
        let generation = serviceGeneration
        await refresh()
        guard serviceGeneration == generation, service === captured else { return }
        await settingsModel.loadAll()
        guard serviceGeneration == generation, service === captured, subscription == nil else { return }
        do {
            let ear = Ear()
            subscription = try captured.homeChanges(listener: ear)
            listening = Task { [weak self] in
                for await heard in ear.stream { await self?.hear(heard) }
            }
        } catch {
            if Self.isUnauthorized(error) {
                unpair()
            } else {
                problem = error.localizedDescription
            }
        }
    }

    private func stopHomeStream() {
        subscription?.cancel()
        subscription = nil
        listening?.cancel()
        listening = nil
    }

    private func hear(_ heard: Heard) async {
        switch heard {
        case .event: await refresh()
        case .connection(let state): connection = state
        case .end: break
        }
    }

    public func refresh() async {
        guard let captured = service else { return }
        let generation = serviceGeneration
        do {
            let loaded = try await captured.sessions()
            guard serviceGeneration == generation, service === captured else { return }
            sessions = loaded
            problem = nil
            _ = await syncGlanceCache()
        } catch {
            guard serviceGeneration == generation, service === captured else { return }
            if Self.isUnauthorized(error) {
                unpair()
            } else {
                problem = error.localizedDescription
            }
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

    /// Opens a chat queued while `NewChatSheet` was dismissing so iOS navigation pushes never race sheet dismissal.
    public func openPendingChat() {
        guard let next = pendingChat else { return }
        pendingChat = nil
        chat?.close()
        chat = next
    }

    /// Starts a chat with `persona` saying `text`, and opens it (or queues it until `openPendingChat()` when
    /// `deferOpen` is true). Returns whether the chat started.
    @discardableResult
    public func start(
        with persona: PersonaCard,
        saying text: String,
        randomId: String? = nil,
        deferOpen: Bool = false
    ) async -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let captured = service, !trimmed.isEmpty else { return false }
        let generation = serviceGeneration
        let key = randomId ?? randomID()
        do {
            let id = try await captured.start(
                persona: persona.id, agent: persona.agent, text: trimmed, randomId: key, files: [])
            guard serviceGeneration == generation, service === captured else { return false }
            let next = ChatModel(id: id, title: persona.name, persona: persona, service: captured)
            problem = nil
            if deferOpen {
                pendingChat = next
                newChat = nil
                await refresh()
            } else {
                newChat = nil
                await refresh()
                guard serviceGeneration == generation, service === captured else { return true }
                chat?.close()
                chat = next
            }
            return true
        } catch {
            guard serviceGeneration == generation, service === captured else { return false }
            if Self.isUnauthorized(error) {
                unpair()
            } else {
                problem = error.localizedDescription
            }
            return false
        }
    }
}
