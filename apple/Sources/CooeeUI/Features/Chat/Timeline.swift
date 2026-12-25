// A thread's items as the chat draws them: the owner's messages, replies, cards and notes one row each, and each
// run of tool calls folded into one group (#533: the header is its latest row with "N tools").
import CooeeFFI
import Foundation

/// One tool call's row.
public struct ToolLine: Equatable, Sendable, Identifiable {
    public var id: UInt64
    public var kind: Kind
    public var subject: String
    public var status: ToolStatus
}

/// One row of the chat.
public enum ChatRow: Equatable, Sendable, Identifiable {
    case you(id: UInt64, text: String, files: [String])
    case agent(id: UInt64, text: String)
    case tools(id: UInt64, [ToolLine])
    case card(id: UInt64, CardView)
    case note(id: UInt64, text: String)
    /// The reply still streaming.
    case streaming(text: String)

    public var id: String {
        switch self {
        case .you(let id, _, _): "y\(id)"
        case .agent(let id, _): "a\(id)"
        case .tools(let id, _): "t\(id)"
        case .card(let id, _): "c\(id)"
        case .note(let id, _): "n\(id)"
        case .streaming: "streaming"
        }
    }
}

public enum Timeline {
    /// The rows for `items` (oldest first), then the streaming reply when there is one.
    public static func rows(_ items: [ChatItem], streaming: String?) -> [ChatRow] {
        var rows: [ChatRow] = []
        for item in items {
            if case .tool(let kind, let subject, let status) = item.body {
                let line = ToolLine(id: item.id, kind: kind, subject: subject, status: status)
                if case .tools(let first, let lines) = rows.last {
                    rows[rows.count - 1] = .tools(id: first, lines + [line])
                } else {
                    rows.append(.tools(id: item.id, [line]))
                }
                continue
            }
            rows.append(row(item))
        }
        if let streaming, !streaming.isEmpty { rows.append(.streaming(text: streaming)) }
        return rows
    }

    private static func row(_ item: ChatItem) -> ChatRow {
        switch item.body {
        case .you(let text, let files, _): .you(id: item.id, text: text, files: files)
        case .agent(let text): .agent(id: item.id, text: text)
        case .card(let card): .card(id: item.id, card)
        case .note(let text): .note(id: item.id, text: text)
        case .tool: .note(id: item.id, text: "")
        }
    }
}

/// Times as rows and pills say them.
public enum Clock {
    /// A row's time: `now`, `12m`, `3h`, `2d`, then the date.
    public static func since(_ ms: UInt64?, now: Date = .now) -> String {
        guard let ms else { return "" }
        let secs = max(0, now.timeIntervalSince1970 - Double(ms) / 1000)
        switch secs {
        case ..<60: return "now"
        case ..<3600: return "\(Int(secs / 60))m"
        case ..<86400: return "\(Int(secs / 3600))h"
        case ..<(7 * 86400): return "\(Int(secs / 86400))d"
        default:
            return Date(timeIntervalSince1970: Double(ms) / 1000).formatted(.dateTime.day().month(.abbreviated))
        }
    }

    /// The working pill's elapsed time: `12s`, `1m 12s`, `1h 4m`.
    public static func elapsed(_ secs: TimeInterval) -> String {
        let s = Int(max(0, secs))
        if s < 60 { return "\(s)s" }
        if s < 3600 { return "\(s / 60)m \(s % 60)s" }
        return "\(s / 3600)h \(s % 3600 / 60)m"
    }
}
