// What the owner wrote in a chat and hasn't sent. It outlives the chat's screen, so leaving a chat keeps it.
import CooeeFFI
import Foundation
import Observation

/// A message that didn't go, kept with its files and idempotency key to send again.
public struct KeptMessage: Equatable, Sendable, Identifiable {
    public let text: String
    public let files: [Attachment]
    public let randomId: String

    public var id: String { randomId }

    public init(text: String, files: [Attachment] = [], randomId: String) {
        self.text = text
        self.files = files
        self.randomId = randomId
    }
}

@MainActor @Observable
public final class Unsent {
    public var draft = ""
    /// Files picked to go with the next message.
    public var attached: [Attachment] = []
    /// The messages that didn't go, oldest first.
    public internal(set) var kept: [KeptMessage] = []

    public init() {}

    func keep(_ message: KeptMessage) { kept.append(message) }

    /// Takes `message` out, to send it again or drop it. Returns whether it was still there.
    @discardableResult
    func take(_ message: KeptMessage) -> Bool {
        let before = kept.count
        kept.removeAll { $0.id == message.id }
        return kept.count < before
    }

    func attach(_ audio: VoiceNoteAudio) {
        attached.append(Attachment(name: audio.filename, data: audio.data))
    }
}
