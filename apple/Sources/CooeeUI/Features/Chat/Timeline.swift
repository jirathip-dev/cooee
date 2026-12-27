// A chat's items as the rows it draws. Replies that follow each other share one run of bubbles, steps fold into
// one line, and an answered card is one line too.
import CooeeFFI
import Foundation

/// One tool call's row.
public struct ToolLine: Equatable, Sendable, Identifiable {
    public var id: UInt64
    public var kind: Kind
    public var subject: String
    public var status: ToolStatus
}

/// A message to react to, and what it was given.
public struct Mark: Equatable, Sendable {
    public var item: UInt64
    public var given: [Reaction]
}

/// One bubble of a reply, or a file under it. The message's last bubble carries its mark.
public struct ReplyPart: Equatable, Sendable, Identifiable {
    public var id: String
    public var blocks: [MarkBlock] = []
    public var mark: Mark?
    public var file: ChatFile?
}

/// One row of the chat.
public enum ChatRow: Equatable, Sendable, Identifiable {
    case day(id: UInt64, text: String)
    case you(Mark, text: String, files: [String])
    case speaker(id: String, Seated)
    case reply(id: String, [ReplyPart])
    case tools(id: UInt64, [ToolLine])
    case card(id: UInt64, CardView)
    case folded(id: UInt64, Folded)
    case ask(RoomAskEvent)
    case failed(ChatFailure)
    case note(id: UInt64, text: String)

    public var id: String {
        switch self {
        case .day(let id, _): "d\(id)"
        case .you(let mark, _, _): "y\(mark.item)"
        case .speaker(let id, _): "s\(id)"
        case .reply(let id, _): id
        case .tools(let id, _): "t\(id)"
        case .card(let id, _), .folded(let id, _): "c\(id)"
        case .ask(let ask): "q\(ask.session)-\(ask.item.id)"
        case .failed: "failed"
        case .note(let id, _): "n\(id)"
        }
    }
}

public enum Timeline {
    /// The rows for `items` (oldest first), then an older ask that waits, the reply still being written, and why it stopped.
    public static func rows(
        _ items: [ChatItem], waiting: ChatItem? = nil, streaming: String? = nil, failure: ChatFailure? = nil, clock: DeviceClock = .now
    ) -> [ChatRow] {
        var rows: [ChatRow] = []
        var before: UInt64?
        for item in items where failure == nil || item.id != failure?.item {
            if let day = dayLine(before: before, at: item.at, clock: clock) {
                rows.append(.day(id: item.id, text: day))
            }
            before = item.at
            add(item, to: &rows)
        }
        if let waiting { add(waiting, to: &rows) }
        if let streaming, !streaming.isEmpty { reply(Markdown.blocks(streaming + "▍"), as: "streaming", nil, in: &rows) }
        if let failure { rows.append(.failed(failure)) }
        return rows
    }

    /// A group's rows: `seat` is who speaks, shown over what they say, with their open cards last.
    static func rows(
        _ items: [ChatItem], waiting: ChatItem? = nil, clock: DeviceClock = .now, asks: [RoomAskEvent], seat: (String) -> Seated?
    ) -> [ChatRow] {
        var rows: [ChatRow] = []
        var before: UInt64?
        var speaker = ""
        for item in items {
            if let day = dayLine(before: before, at: item.at, clock: clock) {
                rows.append(.day(id: item.id, text: day))
                speaker = ""
            }
            before = item.at
            speak(item.speaker, as: "\(item.id)", after: &speaker, in: &rows, seat)
            add(item, to: &rows)
        }
        if let waiting {
            speak(waiting.speaker, as: "\(waiting.id)", after: &speaker, in: &rows, seat)
            add(waiting, to: &rows)
        }
        for ask in asks {
            speak(ask.member, as: "\(ask.session)-\(ask.item.id)", after: &speaker, in: &rows, seat)
            rows.append(.ask(ask))
        }
        return rows
    }

    /// Says who speaks when that changed. The owner and notes have no name over them.
    private static func speak(
        _ who: String, as id: String, after speaker: inout String, in rows: inout [ChatRow], _ seat: (String) -> Seated?
    ) {
        defer { speaker = who }
        guard who != speaker, !who.isEmpty, who != "owner" else { return }
        let bird = PersonaBird(species: .galah, colorway: 0)
        rows.append(.speaker(id: id, seat(who) ?? Seated(id: who, name: who, bird: bird, job: "", handle: who)))
    }

    /// Old messages as their chat shows them. In a group, `seat` is who speaks.
    static func rows(
        _ lines: [HistoryLine], clock: DeviceClock = .now, seat: (String) -> Seated?
    ) -> [ChatRow] {
        var rows: [ChatRow] = []
        var before: UInt64?
        var speaker = ""
        for line in lines {
            if let day = dayLine(before: before, at: line.at, clock: clock) {
                rows.append(.day(id: line.id, text: day))
                speaker = ""
            }
            before = line.at
            let mark = Mark(item: line.id, given: [])
            speak(line.who == "reply" ? "" : line.who, as: "\(line.id)", after: &speaker, in: &rows, seat)
            if line.who == "owner" {
                rows.append(.you(mark, text: line.text, files: []))
            } else {
                reply(Markdown.blocks(line.text), as: "a\(line.id)", nil, in: &rows)
            }
        }
        return rows
    }

    private static func add(_ item: ChatItem, to rows: inout [ChatRow]) {
        let mark = Mark(item: item.id, given: item.reactions)
        let id = "a\(item.id)"
        switch item.body {
        case .you(let text, let files, _): rows.append(.you(mark, text: text, files: files))
        case .agent(let text), .card(.prose(let text), nil): reply(Markdown.blocks(text), as: id, mark, in: &rows)
        case .card(.table(let title, let columns, let cells), nil):
            let table = MarkBlock.table(MarkTable(header: columns, trailing: [], rows: cells))
            reply(Markdown.blocks(title) + [table], as: id, mark, in: &rows)
        case .file(let file): join([ReplyPart(id: id, file: file)], as: id, in: &rows)
        case .card(_, let folded?): rows.append(.folded(id: item.id, folded))
        case .card(let card, nil): rows.append(.card(id: item.id, card))
        case .note(let text): if !text.isEmpty { rows.append(.note(id: item.id, text: text)) }
        case .tool(_, _, .running): break
        case .tool(let kind, let subject, let status):
            let line = ToolLine(id: item.id, kind: kind, subject: subject, status: status)
            if case .tools(let first, let lines) = rows.last {
                rows[rows.count - 1] = .tools(id: first, lines + [line])
            } else {
                rows.append(.tools(id: item.id, [line]))
            }
        }
    }

    private static func reply(_ blocks: [MarkBlock], as id: String, _ mark: Mark?, in rows: inout [ChatRow]) {
        var parts = Markdown.bubbles(blocks).enumerated().map { ReplyPart(id: "\(id)-\($0)", blocks: $1) }
        guard !parts.isEmpty else { return }
        parts[parts.count - 1].mark = mark
        join(parts, as: id, in: &rows)
    }

    private static func join(_ parts: [ReplyPart], as id: String, in rows: inout [ChatRow]) {
        if case .reply(let first, let said) = rows.last {
            rows[rows.count - 1] = .reply(id: first, said + parts)
        } else {
            rows.append(.reply(id: id, parts))
        }
    }
}

extension DeviceClock {
    /// This device's time now.
    public static var now: DeviceClock {
        DeviceClock(
            nowMs: UInt64(Date.now.timeIntervalSince1970 * 1000),
            offsetMin: Int32(TimeZone.current.secondsFromGMT() / 60))
    }
}

/// Times as rows say them.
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
}
