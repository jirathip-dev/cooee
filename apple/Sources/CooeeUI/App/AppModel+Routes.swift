import CooeeFFI
import Foundation

extension AppModel {
    /// Routes a deep link (`cooee://thread/<id>`, `cooee://start/<persona>`, `cooee://call/<persona>`,
    /// `cooee://connector?flow=<id>`) from Widgets, Live Activities, App Intents, Notifications, OAuth callbacks,
    public func handleRoute(_ route: SurfaceRoute) async {
        if case .connector(let flow) = route {
            openSettings(.connectors)
            await settings.connectors.completeSignIn(flow: flow)
            return
        }
        if sessions.rows.isEmpty, service != nil {
            await refresh()
        }
        switch route {
        case .thread(let id):
            openThread(id: id)
        case .start(let personaId):
            if let persona = sessions.personas.first(where: { $0.id == personaId }) {
                newChat = persona
            }
        case .call(let personaId):
            startCall(personaId: personaId)
        case .connector:
            break
        }
    }

    /// Opens `threadId` directly even if it isn't in the current `sessions.rows` list yet.
    public func openThread(id: String) {
        if let row = sessions.rows.first(where: { $0.id == id }) {
            open(row)
        } else if chat?.id != id {
            chat?.close()
            chat = makeChat(id: id, title: "Chat", persona: nil, service: service)
        }
    }

    /// Opens `personaId`'s latest thread and marks it to begin a voice call.
    public func startCall(personaId: String) {
        if let row = sessions.rows.first(where: { $0.persona == personaId }) {
            open(row)
        } else if let persona = sessions.personas.first(where: { $0.id == personaId }) {
            newChat = persona
        }
        pendingCallPersonaId = personaId
    }

    /// Delivers an inline APNs notification action (`allow`, `deny`, `say`, `reply`). One that doesn't arrive keeps
    /// what was typed in its chat, and says so through `onMissedAnswer`.
    public func handlePushAnswer(_ answer: PushAnswer) async {
        let key = randomID()
        do {
            guard let service else { throw SurfaceError.unpaired }
            try await deliver(answer, key: key, to: service)
        } catch {
            keep(answer, key: key)
            await onMissedAnswer?(PushPayload.missed(answer))
        }
        await refresh()
    }

    private func deliver(_ answer: PushAnswer, key: String, to service: ChatService) async throws {
        let (option, value): (String, String?)
        switch answer.action {
        case .allow: (option, value) = ("allow", nil)
        case .deny: (option, value) = ("deny", nil)
        case .say(let text): (option, value) = ("say", text)
        case .reply(let text):
            _ = try await service.send(thread: answer.thread, text: text, randomId: key, files: [])
            return
        }
        guard let item = answer.item else { return }
        try await service.answer(thread: answer.thread, item: item, option: option, value: value, passkey: nil)
    }

    private func keep(_ answer: PushAnswer, key: String) {
        let unsent = unsent(in: answer.thread)
        switch answer.action {
        case .reply(let text): unsent.keep(KeptMessage(text: text, randomId: key))
        case .say(let text) where unsent.draft.isEmpty: unsent.draft = text
        case .say, .allow, .deny: break
        }
    }
}
