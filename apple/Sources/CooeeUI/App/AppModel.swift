// The app (`@Observable`): the server it talks to, Sessions kept fresh by the home stream, the open chat,
// Wave 7 panels/settings/pairing state.
import CooeeFFI
import Foundation
import Observation
import UserNotifications

@MainActor @Observable
public final class AppModel {
    public internal(set) var sessions = Sessions(pinned: [], rows: [], personas: [])
    public internal(set) var hasLoadedHome = false
    public var chat: ChatModel?
    public var newChat: PersonaCard?
    public var showNewGroup = false
    var newBot: BotEditor?
    public let icon = AppIconModel()
    public let push: PushModel
    public var pendingCallPersonaId: String?
    public var problem: String?
    internal(set) var felt: Felt?
    public internal(set) var connection = ConnectionState.live
    let search = HomeSearch()

    // Wave 7 navigation & overlays
    public var showSettings = false
    /// The page Settings opens on; none is its list.
    public var settingsSection: SettingsSection?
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
            push.move(to: service as? PushService)
        }
    }
    /// Where `refresh()` caches Home for widgets; nil, the default, writes nothing. The app sets the App Group folder.
    @ObservationIgnored public var glanceFolder: URL?
    @ObservationIgnored public var pairingTransport: PairingTransport = LivePairingTransport()
    /// Shows a notification for an answer from another one that didn't arrive; the app sets it.
    @ObservationIgnored public var onMissedAnswer: ((UNNotificationContent) async -> Void)?
    @ObservationIgnored public var onCredentialsChange: ((String?, String?) -> Void)?
    @ObservationIgnored private var subscription: Subscription?
    @ObservationIgnored private var listening: Task<Void, Never>?
    @ObservationIgnored internal private(set) var serviceGeneration: UInt64 = 0 {
        didSet { hasLoadedHome = false }
    }
    @ObservationIgnored var pendingChat: ChatModel?
    /// The bot just made, to chat with once its sheet has gone.
    @ObservationIgnored var madeBot: PersonaCard?
    @ObservationIgnored private var unsent: [String: Unsent] = [:]
    @ObservationIgnored internal var panelModels: [String: PersonaPanelModel] = [:]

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

    static func isUnauthorized(_ error: Error) -> Bool {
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
        newBot = nil
        madeBot = nil
        showPanel = false
        unsent.removeAll()
        forgetGlance()
    }

    public func openSettings(_ section: SettingsSection? = nil) {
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
        let created = PersonaPanelModel(
            personaId: personaId, threadId: threadId, service: panelService, connectors: settings.connectors.store)
        panelModels[personaId] = created
        return created
    }

    func forgetPanel(_ bot: String) { panelModels[bot] = nil }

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

    /// What the owner wrote in `thread` and hasn't sent.
    func unsent(in thread: String) -> Unsent {
        if let known = unsent[thread] { return known }
        let fresh = Unsent()
        unsent[thread] = fresh
        return fresh
    }

    internal func makeChat(id: String, title: String, persona: PersonaCard?, service: ChatService?) -> ChatModel {
        let model = ChatModel(id: id, title: title, persona: persona, service: service, unsent: unsent(in: id))
        seat(model)
        let generation = serviceGeneration
        // A late 401 from a chat on a server since replaced (re-paired or unpaired) must not clear the new pairing.
        model.onUnauthorized = { [weak self] in
            guard let self, self.serviceGeneration == generation else { return }
            self.unpair()
        }
        return model
    }

    /// Reads what the rows of Settings say. Settings asks for it when it opens.
    func loadSettings() async {
        async let pages: Void = settings.loadAll()
        async let alerts: Void = push.refresh()
        _ = await (pages, alerts)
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
            push.catchUp()
        } catch {
            guard serviceGeneration == generation, service === captured else { return }
            if Self.isUnauthorized(error) {
                unpair()
            } else {
                problem = error.localizedDescription
            }
        }
    }
}
