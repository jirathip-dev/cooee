// Voice note audio kept for replay in one chat: the least recently played goes first once over the byte limit.
import Foundation

internal struct VoiceNoteCache {
    /// About an hour of 16 kHz mono AAC.
    internal static let defaultLimit = 16 * 1024 * 1024

    private let limit: Int
    /// Oldest play first.
    private var entries: [(name: String, data: Data)] = []

    internal init(limit: Int = Self.defaultLimit) { self.limit = limit }

    internal var bytes: Int { entries.reduce(0) { $0 + $1.data.count } }
    internal var names: [String] { entries.map(\.name) }

    /// The audio kept for `name`, now the most recently played.
    internal mutating func audio(for name: String) -> Data? {
        guard let at = entries.firstIndex(where: { $0.name == name }) else { return nil }
        let entry = entries.remove(at: at)
        entries.append(entry)
        return entry.data
    }

    /// Keeps `data`, evicting older audio to fit; audio over the whole limit isn't kept.
    internal mutating func keep(_ data: Data, for name: String) {
        entries.removeAll { $0.name == name }
        guard data.count <= limit else { return }
        entries.append((name, data))
        var total = bytes
        while total > limit { total -= entries.removeFirst().data.count }
    }

    internal mutating func clear() { entries.removeAll() }
}
