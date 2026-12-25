// What a group's chat adds: whose turn it is, the bots' open cards, and naming a bot with @.
import CooeeFFI
import Foundation

extension ChatModel {
    var isGroup: Bool { !seats.isEmpty }

    /// Bot `id`, also one that has left the group.
    func seat(_ id: String) -> Seated? { (seats + cast).first { $0.id == id } }

    /// A bot's card opened, or was answered: then it folds, until that bot says something.
    func heard(_ ask: RoomAskEvent) {
        if let at = asks.firstIndex(where: { $0.session == ask.session && $0.item.id == ask.item.id }) {
            asks[at] = ask
        } else {
            asks.append(ask)
        }
    }

    /// `text` after picking `bot` for the name being typed at its end.
    func naming(_ bot: Seated) {
        guard let typed = Mention.typed(draft) else { return }
        draft = "\(draft.dropLast(typed.count))\(bot.handle) "
    }
}

extension RoomAskEvent {
    var answered: Bool {
        if case .card(_, .some) = item.body { return true }
        return false
    }
}

enum Mention {
    /// The name being typed after an @ at the end of `draft` (empty: just the @); none when there is no such @.
    static func typed(_ draft: String) -> Substring? {
        guard let at = draft.lastIndex(of: "@") else { return nil }
        if at > draft.startIndex {
            let before = draft[draft.index(before: at)]
            if before.isLetter || before.isNumber { return nil }
        }
        let name = draft[draft.index(after: at)...]
        return name.contains(where: \.isWhitespace) ? nil : name
    }

    /// The bots `draft` may be naming: none once one is named in full.
    static func matches(_ draft: String, in seats: [Seated]) -> [Seated] {
        guard let typed = typed(draft)?.lowercased() else { return [] }
        if seats.contains(where: { $0.handle.lowercased() == typed }) { return [] }
        return seats.filter {
            $0.handle.lowercased().hasPrefix(typed) || $0.name.lowercased().hasPrefix(typed)
        }
    }
}
