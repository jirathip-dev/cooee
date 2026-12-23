// The composer's slash commands (#254 q1333): typing `/` at the start of the field opens the list above the bar,
// filtered as you type; ↵ runs a command with no argument, the cursor fills one with its argument hint.
import Foundation

/// One command the menu and the `/` list offer.
public struct SlashCommand: Equatable, Sendable, Identifiable {
    public var name: String
    public var argument: String?
    public var detail: String
    /// Whose it is: `cooee`, or the persona's name for its agent's.
    public var owner: String

    public var id: String { owner + name }
    /// Runs as soon as it's picked (no argument to fill).
    public var runsNow: Bool { argument == nil }
}

/// A submitted single-line slash command parsed from the composer draft.
public enum ParsedCommand: Equatable, Sendable {
    case stop
    /// `nil` means no model argument was provided; `""` resets to the agent default.
    case model(String?)
}

public enum Commands {
    /// cooee's own commands.
    public static func cooee(model: String) -> [SlashCommand] {
        [
            SlashCommand(name: "/new", argument: nil, detail: "Start a new chat", owner: "cooee"),
            SlashCommand(name: "/stop", argument: nil, detail: "Stop the turn", owner: "cooee"),
            SlashCommand(
                name: "/model", argument: "<model>",
                detail: model.isEmpty ? "Switch the model" : "Switch the model · \(model)", owner: "cooee"),
        ]
    }

    /// The commands `field` asks for: none unless it starts with `/` and is still one word.
    public static func matching(_ field: String, in all: [SlashCommand]) -> [SlashCommand] {
        guard field.hasPrefix("/"), !field.contains(" "), !field.contains(where: \.isNewline) else { return [] }
        let typed = field.lowercased()
        return all.filter { $0.name.lowercased().hasPrefix(typed) }
    }

    /// Parses a trimmed single-line draft into a local slash command, or `nil` for ordinary chat text.
    public static func parse(_ text: String) -> ParsedCommand? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        // `Character.isNewline` also catches CRLF (one `Character`), lone CR, NEL and U+2028/U+2029 separators.
        guard trimmed.hasPrefix("/"), !trimmed.contains(where: \.isNewline) else { return nil }
        let lower = trimmed.lowercased()
        if lower == "/stop" {
            return .stop
        }
        if lower == "/model" {
            return .model(nil)
        }
        if lower.hasPrefix("/model "), let space = trimmed.firstIndex(of: " ") {
            let arg = trimmed[space...].trimmingCharacters(in: .whitespacesAndNewlines)
            if arg.isEmpty { return .model(nil) }
            return .model(arg.lowercased() == "default" ? "" : arg)
        }
        return nil
    }
}
