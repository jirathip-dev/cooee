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
        guard field.hasPrefix("/"), !field.contains(" "), !field.contains("\n") else { return [] }
        let typed = field.lowercased()
        return all.filter { $0.name.lowercased().hasPrefix(typed) }
    }
}
