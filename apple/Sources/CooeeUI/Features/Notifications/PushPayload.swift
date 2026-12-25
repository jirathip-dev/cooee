import Foundation
import UserNotifications

/// An inline notification action tapped on an APNs banner (`approval` or `reply` categories).
public struct PushAnswer: Sendable, Equatable {
    public enum Action: Sendable, Equatable {
        case allow
        case deny
        case say(String)
        case reply(String)
    }

    public let thread: String
    public let item: UInt64?
    public let action: Action

    public init?(action identifier: String, thread: String, item: UInt64?, text: String?) {
        guard !thread.isEmpty else { return nil }
        self.thread = thread
        self.item = item
        switch identifier {
        case "allow":
            guard item != nil else { return nil }
            self.action = .allow
        case "deny":
            guard item != nil else { return nil }
            self.action = .deny
        case "say":
            let trimmed = (text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard item != nil, !trimmed.isEmpty else { return nil }
            self.action = .say(trimmed)
        case "reply":
            let trimmed = (text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return nil }
            self.action = .reply(trimmed)
        default:
            return nil
        }
    }
}

/// Extracts server APNs fields (`aps.thread-id` -> `content.threadIdentifier`, `userInfo["item"]`)
/// and resolves notification tap, inline action, and foreground banner presentation decisions.
public struct PushPayload: Sendable, Equatable {
    public enum Resolution: Sendable, Equatable {
        case openThread(String)
        case answer(PushAnswer)
    }

    public let thread: String
    public let item: UInt64?

    public init?(content: UNNotificationContent) {
        guard !content.threadIdentifier.isEmpty else { return nil }
        self.thread = content.threadIdentifier
        self.item = Self.parseItem(content.userInfo["item"])
    }

    /// Suppresses foreground banners for the thread currently open on screen.
    public static func presentationOptions(
        for content: UNNotificationContent, activeThread: String?
    ) -> UNNotificationPresentationOptions {
        presentationOptions(for: PushPayload(content: content), activeThread: activeThread)
    }

    public static func presentationOptions(
        for payload: PushPayload?, activeThread: String?
    ) -> UNNotificationPresentationOptions {
        if let thread = payload?.thread, thread == activeThread {
            return []
        }
        return [.banner, .list, .sound]
    }

    /// Resolves a notification response (`actionIdentifier`, `content`, optional reply text) into a route or answer.
    public static func resolve(
        actionIdentifier: String, content: UNNotificationContent, replyText: String?
    ) -> Resolution? {
        guard let payload = PushPayload(content: content) else { return nil }
        if actionIdentifier == UNNotificationDefaultActionIdentifier {
            return .openThread(payload.thread)
        }
        if let answer = PushAnswer(
            action: actionIdentifier,
            thread: payload.thread,
            item: payload.item,
            text: replyText
        ) {
            return .answer(answer)
        }
        return nil
    }

    /// What tells the owner that `answer` didn't arrive. A tap opens its chat, where a reply waits to be sent again.
    public static func missed(_ answer: PushAnswer) -> UNNotificationContent {
        let content = UNMutableNotificationContent()
        content.title = "Not sent"
        content.threadIdentifier = answer.thread
        content.sound = .default
        switch answer.action {
        case .reply(let text): content.body = "“\(text)” is kept in the chat. Tap to send it again."
        case .say(let text): content.body = "“\(text)” didn’t reach the bot. Tap to answer in the chat."
        case .allow, .deny: content.body = "Your answer didn’t reach the bot. Tap to answer in the chat."
        }
        return content
    }

    private static func parseItem(_ raw: Any?) -> UInt64? {
        if let value = raw as? UInt64 { return value }
        if let value = raw as? Int, value >= 0 { return UInt64(value) }
        if let num = raw as? NSNumber,
            CFGetTypeID(num) != CFBooleanGetTypeID(),
            num.int64Value >= 0
        {
            return num.uint64Value
        }
        if let str = raw as? String { return UInt64(str) }
        return nil
    }
}
