// The app (`@Observable`): the server it talks to, Sessions kept fresh by the home stream, the open chat,
// Wave 7 panels/settings/pairing state.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class AppModel {
    public internal(set) var sessions = Sessions(pinned: [], rows: [], personas: [])
    public internal(set) var hasLoadedHome = false
    public var chat: ChatModel?
    public var newChat: PersonaCard?
    public var showNewGroup = false
    public let icon = AppIconModel()
    public let push: PushModel
    public var pendingCallPersonaId: String?
    public var problem: String?
    private(set) var felt: Felt?
    public internal(set) var connection = ConnectionState.live
    let search = HomeSearch()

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

    public private(set) var settings: SettingsModel
    public private(set) var pairingModel: PairingModel?
    public private(set) var deviceName: String

    @ObservationIgnored internal private(set) var service: ChatService? {
        didSet {
            search.disconnect()
            push.service = service as? PushService
        }
    }
    /// Where `refresh()` caches Home for widgets; nil, the default, writes nothing. The app sets the App Group folder.
    @ObservationIgnored public var glanceFolder: URL?
    @ObservationIgnored public var pairingTransport: PairingTransport = LivePairingTransport()
    @ObservationIgnored public var onCredentialsChange: ((String?, String?) -> Void)?
    @ObservationIgnored private var subscription: Subscription?
    @ObservationIgnored private var listening: Task<Void, Never>?
    @ObservationIgnored private var serviceGeneration: UInt64 = 0 {
        didSet { hasLoadedHome = false }
    }
    @ObservationIgnored private var pendingChat: ChatModel?
    @ObservationIgnored private var panelModels: [String: PersonaPanelModel] = [:]

    /// Whether a server is set up (or `-fixtures` demo mode); not whether it answers.
    public var isPaired: Bool { service != nil }

    /// The Wave 7 service view of `service`, when available.
    public var panelService: PanelService? { service as? PanelService }

    public init(
        service: ChatService?,
        problem: String? = nil,
        device: String = "Mac"
    ) {
        self.service = service
        self.push = PushModel(service: service as? PushService)
        self.problem = problem
        self.deviceName = device
        let panel = service as? PanelService
        self.settings = SettingsModel(service: panel)
        search.source = { [weak self] in (self?.service as? SearchService, self?.connection == .offline) }
    }

    private static func isUnauthorized(_ error: Error) -> Bool {
        if case let FfiError.Http(status, _) = error, status == 401 { return true }
        return false
    }

    /// Switches the app to a freshly paired server and persists its URL & token.
    public func pair(url: String, token: String) {
        do {
            let client = try CooeeClient(server: Server(url: url, token: token), device: deviceName, retryMs: 2000)
            stopHomeStream()
            serviceGeneration &+= 1
            closeChats()
            service = client
            connection = .live
            sessions = Sessions(pinned: [], rows: [], personas: [])
            settings = SettingsModel(service: client)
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
        closeChats()
        service = nil
        connection = .live
        problem = nil
        sessions = Sessions(pinned: [], rows: [], personas: [])
        settings = SettingsModel(service: nil)
        panelModels.removeAll()
        onCredentialsChange?(nil, nil)
    }

    /// Closes the open, queued and new chats: they belong to the server being left.
    private func closeChats() {
        chat?.close()
        chat = nil
        pendingChat?.close()
        pendingChat = nil
        newChat = nil
        showNewGroup = false
        showPanel = false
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

    internal var hasHomeSubscription: Bool { subscription != nil }

    internal func makeChat(id: String, title: String, persona: PersonaCard?, service: ChatService?) -> ChatModel {
        let model = ChatModel(id: id, title: title, persona: persona, service: service)
        seat(model)
        let generation = serviceGeneration
        // A late 401 from a chat on a server since replaced (re-paired or unpaired) must not clear the new pairing.
        model.onUnauthorized = { [weak self] in
            guard let self, self.serviceGeneration == generation else { return }
            self.unpair()
        }
        return model
    }

    /// Loads Sessions and Settings, then reloads Sessions whenever the home stream reports a change.
    public func start() async {
        guard let captured = service else { return }
        let generation = serviceGeneration
        await refresh()
        guard serviceGeneration == generation, service === captured else { return }
        await settings.loadAll()
        guard serviceGeneration == generation, service === captured, subscription == nil else { return }
        do {
            let ear = Ear()
            subscription = try captured.homeChanges(listener: ear)
            connection = .live
            listening = Task { [weak self] in
                for await heard in ear.stream {
                    guard !Task.isCancelled else { break }
                    await self?.hear(heard, generation: generation)
                }
            }
        } catch {
            if Self.isUnauthorized(error) {
                unpair()
            } else {
                connection = .offline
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

    internal func hear(_ heard: Heard) async {
        await hear(heard, generation: serviceGeneration)
    }

    private func hear(_ heard: Heard, generation: UInt64) async {
        guard serviceGeneration == generation else { return }
        switch heard {
        case .event: await refresh()
        case .connection(let state): connection = state
        case .end(let error):
            stopHomeStream()
            if let error, Self.isUnauthorized(error) {
                unpair()
            } else {
                connection = .offline
                if let error { problem = error.localizedDescription }
            }
        }
    }

    public func refresh() async {
        guard let captured = service else { return }
        let generation = serviceGeneration
        do {
            let loaded = try await captured.sessions()
            guard serviceGeneration == generation, service === captured else { return }
            sessions = loaded
            hasLoadedHome = true
            problem = nil
            if let chat { seat(chat) }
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

    /// Makes `what` from `row`'s menu, then shows Home as it is now.
    public func move(_ row: SessionRow, _ what: ChatMove) async {
        guard let service else { return }
        do {
            try await service.moveChat(thread: row.id, bot: row.about.bot, what: what)
            if what == .hide, chat?.id == row.id {
                chat?.close()
                chat = nil
            }
            felt = .next(.picked, after: felt)
            await refresh()
        } catch {
            problem = error.localizedDescription
            felt = .next(.failed, after: felt)
        }
    }

    /// Opens `row`'s chat.
    public func open(_ row: SessionRow) {
        chat?.close()
        chat = chat(of: row)
    }

    /// Opens `row`'s chat once the sheet over it has gone.
    func openNext(_ row: SessionRow) { pendingChat = chat(of: row) }

    private func chat(of row: SessionRow) -> ChatModel {
        let persona = sessions.personas.first { $0.id == row.persona }
        return makeChat(id: row.id, title: row.title, persona: persona, service: service)
    }

    func feel(_ what: Feel) { felt = .next(what, after: felt) }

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
            felt = .next(.sent, after: felt)
            let next = makeChat(id: id, title: persona.name, persona: persona, service: captured)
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
