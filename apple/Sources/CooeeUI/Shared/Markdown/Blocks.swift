// A reply's markdown as typed blocks (#245): paragraphs keep every `\n` (#243), headings, lists with task marks
// and levels, quotes, fenced code (open while it streams), GFM tables with right-aligned columns, and rules.
// Inline styling (bold, italic, code, links) is Apple's `AttributedString` parser, per block. Apple's `.full`
// parser turns a paragraph's soft breaks into spaces (#243), so blocks come from this small scanner instead.
import Foundation

/// One block of a reply.
public enum MarkBlock: Equatable, Sendable {
    case paragraph(String)
    case heading(level: Int, text: String)
    case list([MarkItem])
    case quote(String)
    case code(lang: String, text: String)
    case table(MarkTable)
    case rule

    /// What it says, without its marks.
    var words: String {
        switch self {
        case .paragraph(let text), .heading(_, let text), .quote(let text): String(Inline.attributed(text).characters)
        case .code(_, let text): text
        case .list(let items): items.map { String(Inline.attributed($0.text).characters) }.joined(separator: " ")
        case .table(let table): ([table.header] + table.rows).joined().joined(separator: " ")
        case .rule: ""
        }
    }

    fileprivate var alone: Bool {
        switch self {
        case .table, .code: true
        default: false
        }
    }
}

/// One list item: its depth, its number (none: a bullet), its task mark (none: not a task) and its text.
public struct MarkItem: Equatable, Sendable {
    public var level: Int
    public var ordinal: Int?
    public var done: Bool?
    public var text: String
}

/// A table: the head row, the columns aligned right, and the rows.
public struct MarkTable: Equatable, Sendable {
    public var header: [String]
    public var trailing: Set<Int>
    public var rows: [[String]]
}

/// Splits markdown into blocks.
public enum Markdown {
    public static func blocks(_ text: String) -> [MarkBlock] {
        let lines = text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        var scan = Scan(lines: lines)
        var out: [MarkBlock] = []
        while let block = scan.next() { out.append(block) }
        return out
    }

    /// `blocks` as a reply's bubbles: a table or code has its own, the text around it shares one.
    static func bubbles(_ blocks: [MarkBlock]) -> [[MarkBlock]] {
        blocks.reduce(into: []) { bubbles, block in
            if let last = bubbles.last?.last, !last.alone, !block.alone {
                bubbles[bubbles.count - 1].append(block)
            } else {
                bubbles.append([block])
            }
        }
    }
}

private struct Scan {
    let lines: [String]
    var at = 0

    init(lines: [String]) { self.lines = lines }

    mutating func next() -> MarkBlock? {
        while at < lines.count, lines[at].trimmingCharacters(in: .whitespaces).isEmpty { at += 1 }
        guard at < lines.count else { return nil }
        let line = lines[at]
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        if trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") { return fence(String(trimmed.prefix(3))) }
        if let heading = Self.heading(trimmed) {
            at += 1
            return heading
        }
        if Self.isRule(trimmed) {
            at += 1
            return .rule
        }
        if trimmed.hasPrefix(">") { return quote() }
        if Self.item(line) != nil { return list() }
        if trimmed.hasPrefix("|"), at + 1 < lines.count, Self.isDivider(lines[at + 1]) { return table() }
        return paragraph()
    }

    private mutating func fence(_ mark: String) -> MarkBlock {
        let lang = lines[at].trimmingCharacters(in: .whitespaces).dropFirst(3).trimmingCharacters(in: .whitespaces)
        at += 1
        var body: [String] = []
        while at < lines.count, !lines[at].trimmingCharacters(in: .whitespaces).hasPrefix(mark) {
            body.append(lines[at])
            at += 1
        }
        at += 1
        return .code(lang: lang, text: body.joined(separator: "\n"))
    }

    private mutating func quote() -> MarkBlock {
        var body: [String] = []
        while at < lines.count, lines[at].trimmingCharacters(in: .whitespaces).hasPrefix(">") {
            let line = lines[at].trimmingCharacters(in: .whitespaces).dropFirst()
            body.append(line.hasPrefix(" ") ? String(line.dropFirst()) : String(line))
            at += 1
        }
        return .quote(body.joined(separator: "\n"))
    }

    private mutating func list() -> MarkBlock {
        var items: [MarkItem] = []
        while at < lines.count, let item = Self.item(lines[at]) {
            items.append(item)
            at += 1
        }
        return .list(items)
    }

    private mutating func table() -> MarkBlock {
        let header = Self.cells(lines[at])
        let aligned = Self.cells(lines[at + 1]).enumerated().filter { $0.element.hasSuffix(":") }
        at += 2
        var rows: [[String]] = []
        while at < lines.count, lines[at].trimmingCharacters(in: .whitespaces).hasPrefix("|") {
            rows.append(Self.cells(lines[at]))
            at += 1
        }
        return .table(MarkTable(header: header, trailing: Set(aligned.map(\.offset)), rows: rows))
    }

    private mutating func paragraph() -> MarkBlock {
        var body: [String] = []
        while at < lines.count {
            let line = lines[at]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            let table = trimmed.hasPrefix("|") && at + 1 < lines.count && Self.isDivider(lines[at + 1])
            let starts =
                trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") || trimmed.hasPrefix(">")
                || Self.heading(trimmed) != nil || table
            let breaks = starts || Self.item(line) != nil || Self.isRule(trimmed)
            if trimmed.isEmpty || (!body.isEmpty && breaks) { break }
            body.append(trimmed)
            at += 1
        }
        return .paragraph(body.joined(separator: "\n"))
    }
}

extension Scan {
    static func heading(_ line: String) -> MarkBlock? {
        let hashes = line.prefix { $0 == "#" }.count
        guard (1...6).contains(hashes), line.dropFirst(hashes).first == " " else { return nil }
        return .heading(level: hashes, text: line.dropFirst(hashes + 1).trimmingCharacters(in: .whitespaces))
    }

    static func isRule(_ line: String) -> Bool {
        let marks = line.filter { $0 != " " }
        guard marks.count >= 3, let first = marks.first, "-*_".contains(first) else { return false }
        return marks.allSatisfy { $0 == first }
    }

    static func isDivider(_ line: String) -> Bool {
        let t = line.trimmingCharacters(in: .whitespaces)
        return t.hasPrefix("|") && t.contains("-") && t.allSatisfy { "|-: ".contains($0) }
    }

    static func cells(_ line: String) -> [String] {
        var t = line.trimmingCharacters(in: .whitespaces)
        if t.hasPrefix("|") { t.removeFirst() }
        if t.hasSuffix("|") { t.removeLast() }
        return t.components(separatedBy: "|").map { $0.trimmingCharacters(in: .whitespaces) }
    }

    /// A list line: two spaces (or a tab) per level, then `-`, `*`, `+` or `N.`, then an optional `[ ]`/`[x]`.
    static func item(_ line: String) -> MarkItem? {
        let indent = line.prefix { $0 == " " || $0 == "\t" }
        let level = indent.reduce(0) { $0 + ($1 == "\t" ? 2 : 1) } / 2
        var rest = line.dropFirst(indent.count)
        var ordinal: Int?
        if let mark = rest.first, "-*+".contains(mark), rest.dropFirst().first == " " {
            rest = rest.dropFirst(2)
        } else {
            let digits = rest.prefix { $0.isNumber }
            guard !digits.isEmpty, digits.count < 4, rest.dropFirst(digits.count).hasPrefix(". ") else { return nil }
            ordinal = Int(digits)
            rest = rest.dropFirst(digits.count + 2)
        }
        var done: Bool?
        if rest.hasPrefix("[ ] ") || rest.hasPrefix("[x] ") || rest.hasPrefix("[X] ") {
            done = rest.dropFirst().first != " "
            rest = rest.dropFirst(4)
        }
        return MarkItem(level: level, ordinal: ordinal, done: done, text: String(rest))
    }
}

/// Inline markdown (bold, italic, code, links) with every line break kept.
public enum Inline {
    public static func attributed(_ text: String) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(
            interpretedSyntax: .inlineOnlyPreservingWhitespace, failurePolicy: .returnPartiallyParsedIfPossible)
        return (try? AttributedString(markdown: text, options: options)) ?? AttributedString(text)
    }
}
