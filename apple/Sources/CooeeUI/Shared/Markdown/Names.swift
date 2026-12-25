import CooeeFFI
import SwiftUI

extension EnvironmentValues {
    /// The bots a message here can name with @.
    @Entry var named: [Seated] = []
}

extension AttributedString {
    /// This text with the names of `bots` in bold.
    func naming(_ bots: [Seated]) -> AttributedString {
        guard !bots.isEmpty, characters.contains("@") else { return self }
        var out = self
        var at = out.startIndex
        for part in mentionParts(text: String(characters), bots: bots) {
            let end = out.index(at, offsetByCharacters: part.text.count)
            if part.marked { out[at..<end].inlinePresentationIntent = .stronglyEmphasized }
            at = end
        }
        return out
    }
}
