// Code colours (#245 `Syntax`): keywords, strings, numbers and `@attrs`, types, calls and comments, by a small
// tokenizer that needs no grammar per language.
import Foundation

/// What a run of code is.
public enum CodeToken: Equatable, Sendable {
    case plain, keyword, string, number, type, call, comment
}

public enum Syntax {
    private static let keywords: Set<String> = [
        "let", "var", "fn", "func", "def", "class", "struct", "enum", "impl", "trait", "pub", "return", "if", "else",
        "for", "while", "in", "match", "case", "switch", "import", "use", "from", "mod", "const", "static", "async",
        "await", "try", "throw", "throws", "self", "Self", "true", "false", "nil", "None", "null", "mut", "where",
        "select", "from", "where", "and", "or", "not", "as", "type", "interface", "export", "function", "new",
        "SELECT", "FROM", "WHERE", "AND", "OR", "ORDER", "BY", "GROUP", "INSERT", "UPDATE", "JOIN",
    ]

    /// `line`'s runs, in order.
    public static func tokens(_ line: String) -> [(CodeToken, String)] {
        var out: [(CodeToken, String)] = []
        var rest = Substring(line)
        while let c = rest.first {
            let (token, length) = next(rest, c)
            out.append((token, String(rest.prefix(length))))
            rest = rest.dropFirst(length)
        }
        return out
    }

    private static func next(_ rest: Substring, _ c: Character) -> (CodeToken, Int) {
        if rest.hasPrefix("//") || c == "#" && rest.dropFirst().first == " " || rest.hasPrefix("--") {
            return (.comment, rest.count)
        }
        if c == "\"" || c == "'" || c == "`" {
            let end = rest.dropFirst().firstIndex(of: c).map { rest.distance(from: rest.startIndex, to: $0) + 1 }
            return (.string, end ?? rest.count)
        }
        if c.isNumber {
            return (.number, rest.prefix { $0.isNumber || $0 == "." || $0 == "_" }.count)
        }
        if c == "@" {
            return (.number, 1 + rest.dropFirst().prefix(while: isWord).count)
        }
        guard isWord(c) else { return (.plain, 1) }
        let word = rest.prefix(while: isWord)
        let after = rest.dropFirst(word.count).first
        if keywords.contains(String(word)) { return (.keyword, word.count) }
        if after == "(" || after == "!" { return (.call, word.count) }
        if word.first?.isUppercase == true { return (.type, word.count) }
        return (.plain, word.count)
    }

    private static func isWord(_ c: Character) -> Bool { c.isLetter || c.isNumber || c == "_" }
}
