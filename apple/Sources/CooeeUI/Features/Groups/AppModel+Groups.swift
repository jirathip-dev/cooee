import CooeeFFI
import Foundation

extension AppModel {
    /// Gives an open chat its bot, or a group's its bots and name, as Home has them now.
    func seat(_ chat: ChatModel) {
        chat.cast = sessions.personas.map(Seated.init)
        if let bot = sessions.personas.first(where: { $0.id == chat.persona?.id }), bot != chat.persona {
            if chat.title == chat.persona?.name { chat.title = bot.name }
            chat.persona = bot
        }
        guard let row = sessions.rows.first(where: { $0.id == chat.id }), !row.members.isEmpty else { return }
        chat.seats = row.members
        chat.title = row.title
    }

    /// Makes a group of `bots`, to open once its sheet has gone. Answers why it couldn't.
    func createGroup(_ title: String, _ bots: [String], key: String) async -> String? {
        guard let service = service as? GroupService else { return nil }
        do {
            let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
            let id = try await service.createGroup(title: title, members: bots, randomId: key)
            await refresh()
            guard let row = sessions.rows.first(where: { $0.id == id }) else { return "Couldn’t open the group." }
            openNext(row)
            feel(.picked)
            return nil
        } catch {
            feel(.failed)
            return error.localizedDescription
        }
    }

    /// Puts `bot` in the group at place `at` (none: last), or moves it there. Answers why it couldn't.
    func seat(_ bot: String, at place: Int? = nil, in chat: ChatModel) async -> String? {
        await change { try await $0.seatBot(thread: chat.id, bot: bot, at: place.map(UInt32.init)) }
    }

    func unseat(_ bot: String, from chat: ChatModel) async -> String? {
        await change { try await $0.unseatBot(thread: chat.id, bot: bot) }
    }

    private func change(_ make: (GroupService) async throws -> Void) async -> String? {
        guard let service = service as? GroupService else { return nil }
        do {
            try await make(service)
            feel(.picked)
            await refresh()
            return nil
        } catch {
            feel(.failed)
            return error.localizedDescription
        }
    }
}
