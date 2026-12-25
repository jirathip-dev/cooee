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
        } else {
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

    /// Delivers an inline APNs notification action (`allow`, `deny`, `say`, `reply`).
    public func handlePushAnswer(_ answer: PushAnswer) async {
        guard let service else { return }
        switch answer.action {
        case .allow:
            guard let item = answer.item else { return }
            try? await service.answer(thread: answer.thread, item: item, option: "allow", value: nil, passkey: nil)
        case .deny:
            guard let item = answer.item else { return }
            try? await service.answer(thread: answer.thread, item: item, option: "deny", value: nil, passkey: nil)
        case .say(let text):
            guard let item = answer.item else { return }
            try? await service.answer(thread: answer.thread, item: item, option: "say", value: text, passkey: nil)
        case .reply(let text):
            _ = try? await service.send(thread: answer.thread, text: text, randomId: randomID(), files: [])
        }
        await refresh()
    }
}
