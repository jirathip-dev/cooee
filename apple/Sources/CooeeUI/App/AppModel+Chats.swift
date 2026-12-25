import CooeeFFI
import Foundation

// Opening, starting and moving chats.
extension AppModel {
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

    /// Opens `row`'s chat. The one already open stays as it is, with its call.
    public func open(_ row: SessionRow) {
        guard chat?.id != row.id else { return }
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
        guard chat?.id != next.id else { return }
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
