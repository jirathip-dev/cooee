// One open chat (`@Observable`): its page, its stream folded in as it arrives, the turn and its queue, the
// composer's draft, and the owner's moves (send or queue, stop, send now / edit / remove, answer a card). A send
// that fails keeps its text as an unsent bubble.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class ChatModel: Identifiable {
    public let id: String
    public var title: String
    public var persona: PersonaCard?
    public internal(set) var items: [ChatItem] = []
    public internal(set) var turn = TurnState.idle
    public internal(set) var queue: [QueuedMessage] = []
    /// Why the last message got no reply.
    public internal(set) var failure: ChatFailure?
    public internal(set) var pending: String?
    public let unsent: Unsent
    private(set) var felt: Felt?
    /// The file shown over the chat.
    var opened: OpenFile?
    public internal(set) var workingSince: Date?
    /// The oldest ask that waits on the owner, while its item isn't loaded.
    private(set) var waiting: ChatItem?
    /// A group's bots, in the order they answer; none in a chat with one bot.
    var seats: [Seated] = []
    /// Every bot there is, to name one that left the group.
    @ObservationIgnored var cast: [Seated] = []
    /// The cards of a group's bots.
    var asks: [RoomAskEvent] = []
    /// Whose turn it is in a group.
    private(set) var taking: RoomTurn?
    /// The owner stopped the turn.
    var stopped = false
    public internal(set) var connection = ConnectionState.live
    public var problem: String?
    internal var cursor = ""

    public typealias KeyProvider = @Sendable (URL) throws -> DeviceKey

    public let call: CallModel
    public let voiceNote: VoiceNoteModel
    public let dictation: DictationModel

    @ObservationIgnored internal let service: ChatService?
    @ObservationIgnored internal let deviceKey: KeyProvider
    @ObservationIgnored public var onUnauthorized: (() -> Void)?
    @ObservationIgnored internal var queuedFiles: [String: [Attachment]] = [:]
    @ObservationIgnored private var epoch: UInt64 = 0
    @ObservationIgnored private var markedRead: UInt64 = 0
    @ObservationIgnored private var subscription: Subscription?
    @ObservationIgnored private var listening: Task<Void, Never>?
    @ObservationIgnored private var reloading: Task<Void, Never>?

    public init(
        id: String,
        title: String,
        persona: PersonaCard?,
        service: ChatService?,
        unsent: Unsent? = nil,
        deviceKey: @escaping KeyProvider = { try DeviceKeychain(server: $0).key() },
        call: CallModel = CallModel(),
        voiceNote: VoiceNoteModel = VoiceNoteModel(),
        dictation: DictationModel = DictationModel()
    ) {
        self.id = id
        self.title = title
        self.persona = persona
        self.service = service
        self.deviceKey = deviceKey
        let unsent = unsent ?? Unsent()
        self.unsent = unsent
        self.call = call
        self.voiceNote = voiceNote
        self.dictation = dictation
        voiceNote.onLeft = { unsent.attach($0) }
        self.call.canStartCapture = { [weak self] in
            guard let self else { return false }
            return !self.dictation.isCapturing && !self.voiceNote.isCapturing
        }
        self.dictation.canStartCapture = { [weak self] in
            guard let self else { return false }
            return !self.call.isCapturing && !self.voiceNote.isCapturing
        }
        self.voiceNote.canStartCapture = { [weak self] in
            guard let self else { return false }
            return !self.call.isCapturing && !self.dictation.isCapturing
        }
    }

    public var draft: String {
        get { unsent.draft }
        set { unsent.draft = newValue }
    }

    public var attached: [Attachment] {
        get { unsent.attached }
        set { unsent.attached = newValue }
    }

    public var kept: [KeptMessage] { unsent.kept }

    /// The chat's rows, the streaming reply last.
    public var rows: [ChatRow] {
        if isGroup { return Timeline.rows(items, waiting: waiting, asks: asks) { seat($0) } }
        return Timeline.rows(items, waiting: waiting, streaming: turn.working ? turn.text : nil, failure: failure)
    }

    /// The composer's commands.
    public var commands: [SlashCommand] {
        let all = Commands.cooee(model: persona?.model ?? "")
        return isGroup ? all.filter { $0.name == "/stop" } : all
    }

    /// Highest-priority error visible above the composer, including call startup, dictation, and voice note failures.
    public var activeProblem: String? {
        problem ?? call.error ?? dictation.error ?? voiceNote.error
    }

    internal var hasStreamSubscription: Bool { subscription != nil }

    /// Loads the page, follows the stream, and marks what is shown as read.
    public func open() async {
        guard let service else { return }
        epoch &+= 1
        let current = epoch
        cancelStream()
        do {
            let page = try await service.page(thread: id, around: nil, before: 50)
            guard epoch == current, !Task.isCancelled else { return }
            show(page)
            problem = nil
            connection = .live
            follow(service, epoch: current)
            await markReadIfNeeded(service)
        } catch {
            guard epoch == current, !Task.isCancelled else { return }
            fail(error)
        }
    }

    /// Surfaces `error`, and hands a 401 to the app so it unpairs.
    private func fail(_ error: Error) {
        problem = error.localizedDescription
        if case let FfiError.Http(status, _) = error, status == 401 {
            onUnauthorized?()
        }
    }

    public func close() {
        epoch &+= 1
        cancelStream()
        reloading?.cancel()
        reloading = nil
        call.close()
        dictation.close()
        voiceNote.close()
    }

    internal func show(_ page: ThreadPage) {
        items = page.items
        waiting = page.waiting
        asks = page.asks
        taking = page.taking
        setTurn(page.turn)
        setQueue(page.queue)
        pending = page.pending
        cursor = page.cursor
    }

    internal func setQueue(_ updated: [QueuedMessage]) {
        queue = updated
        let active = Set(updated.map(\.randomId))
        queuedFiles = queuedFiles.filter { active.contains($0.key) }
    }

    private func cancelStream() {
        subscription?.cancel()
        subscription = nil
        listening?.cancel()
        listening = nil
    }

    private func follow(_ service: ChatService, epoch: UInt64) {
        cancelStream()
        let ear = Ear()
        do {
            subscription = try service.events(threadId: id, since: cursor, listener: ear)
        } catch {
            connection = .offline
            fail(error)
            return
        }
        listening = Task { [weak self] in
            for await heard in ear.stream {
                guard !Task.isCancelled else { break }
                await self?.hear(heard, epoch: epoch)
            }
        }
    }

    internal func hear(_ heard: Heard) async {
        await hear(heard, epoch: epoch)
    }

    private func hear(_ heard: Heard, epoch: UInt64) async {
        guard self.epoch == epoch else { return }
        switch heard {
        case .event(let event):
            apply(event)
            if case .item = event, let service { await markReadIfNeeded(service) }
        case .connection(let state): connection = state
        case .end(let error):
            cancelStream()
            if let error {
                connection = .offline
                fail(error)
            } else {
                connection = reloading == nil ? .offline : .reconnecting
            }
        }
    }

    /// Folds one stream event in.
    public func apply(_ event: StreamEvent) {
        switch event {
        case .item(let item): upsert(item)
        case .text(let text):
            turn.text += text
            call.handleDelta(text)
        case .state(let turn):
            let before = self.turn
            setTurn(turn)
            feel(from: before)
        case .queue(let queued): setQueue(queued)
        case .reset:
            reloading?.cancel()
            reloading = Task { [weak self] in await self?.open() }
        case .roomAsk(let ask): heard(ask)
        case .roomTurn(let turn): taking = turn
        case .roomStop: (taking, asks) = (nil, [])
        case .changed, .alert, .alertOver: break
        }
    }

    private func upsert(_ item: ChatItem) {
        let added: Bool
        if waiting?.id == item.id { waiting = nil }
        if let at = items.firstIndex(where: { $0.id == item.id }) {
            items[at] = item
            added = false
        } else {
            items.append(item)
            items.sort { $0.id < $1.id }
            added = true
        }
        if added, items.last?.id == item.id, case .agent(let text) = item.body {
            turn.text = ""
            call.handleAgentReply(text)
        }
        if case .tool(_, let subject, let status) = item.body {
            call.handleToolActivity(status == .running ? subject : nil)
        }
        if added, case .you = item.body { pending = nil }
        if added { asks.removeAll { $0.member == item.speaker && $0.answered } }
        settle()
    }

    private func settle() {
        let failed = !turn.replying && !["", "done"].contains(turn.state)
        failure = failed ? chatFailure(turn: turn, items: items) : nil
    }

    func feel(_ what: Feel) { felt = .next(what, after: felt) }

    /// Taps for a turn that ended or paused while the owner watched. A call has its own sounds.
    private func feel(from before: TurnState) {
        guard !call.active else { return }
        if turn.state == "blocked", before.state != "blocked" {
            feel(.needsYou)
        } else if before.replying, !turn.replying, !stopped {
            if failure != nil { feel(.failed) } else if turn.state == "done" { feel(.replied) }
        }
    }

    private func markReadIfNeeded(_ service: ChatService) async {
        guard let last = items.last?.id, last > markedRead else { return }
        do {
            try await service.markRead(thread: id, item: last)
            markedRead = max(markedRead, last)
        } catch {}
    }

    private func setTurn(_ new: TurnState) {
        if new.working, !turn.working || workingSince == nil { workingSince = .now }
        if !new.working { workingSince = nil }
        if new.working, !turn.working { stopped = false }
        turn = new
        call.handleTurnState(new)
        settle()
    }
}

extension ChatModel: Hashable {
    public nonisolated static func == (a: ChatModel, b: ChatModel) -> Bool { a === b }
    public nonisolated func hash(into hasher: inout Hasher) { hasher.combine(ObjectIdentifier(self)) }
}
