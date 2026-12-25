// Demo rules.
import CooeeFFI
import Foundation

extension FixtureService: RulesService {
    public func rules(personaId: String) async throws -> [RuleItem] {
        store.with { s in
            if let existing = s.rules[personaId] { return existing }
            let seeded = Fixtures.sampleRules(for: personaId)
            s.rules[personaId] = seeded
            return seeded
        }
    }

    public func addRule(personaId: String, rule: NewRuleInput) async throws -> RuleItem {
        let pattern = rule.pattern.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !pattern.isEmpty else { throw FfiError.Http(status: 400, text: "Enter a pattern to match.") }
        if let f = rule.folder, !(f.hasPrefix("/") || f == "~" || f.hasPrefix("~/")) {
            throw FfiError.Http(status: 400, text: "a rule's folder is an absolute path")
        }
        return store.with { s in
            let verb = rule.effect == .deny ? "Deny" : rule.effect == .ask ? "Ask before" : "Allow"
            let item = RuleItem(
                id: "r-\(UUID().uuidString.prefix(6))", effect: rule.effect, kind: rule.kind,
                pattern: pattern, folder: rule.folder, by: "user", at: Fixtures.ago(0),
                words: "\(verb) \(rule.kind.word.lowercased()) \(pattern)")
            var list = s.rules[personaId] ?? Fixtures.sampleRules(for: personaId)
            list.insert(item, at: 0)
            s.rules[personaId] = list
            return item
        }
    }

    public func removeRule(personaId: String, ruleId: String) async throws {
        store.with { $0.rules[personaId]?.removeAll { $0.id == ruleId } }
    }

    public func asksMode(personaId: String) async throws -> AsksModeKind { store.with { $0.asksMode[personaId] ?? .risky } }

    public func setAsksMode(personaId: String, mode: AsksModeKind) async throws -> AsksModeKind {
        store.with { $0.asksMode[personaId] = mode; return mode }
    }
}

extension Fixtures {
    public static func sampleRules(for personaId: String) -> [RuleItem] {
        [
            RuleItem(
                id: "r-deny", effect: .deny, kind: .run, pattern: "git push --force*", folder: nil,
                by: "user", at: ago(1440), words: "Deny running git push --force*"),
            RuleItem(
                id: "r-ask", effect: .ask, kind: .edit, pattern: "~/.ssh/*", folder: nil,
                by: "starter", at: ago(2880), words: "Ask before editing ~/.ssh/*"),
            RuleItem(
                id: "r-fetch", effect: .allow, kind: .fetch, pattern: "sec.gov/*", folder: nil,
                by: "card", at: ago(180), words: "Allow fetching sec.gov/*"),
            RuleItem(
                id: "r-read", effect: .allow, kind: .read, pattern: "~/research/**",
                folder: personaId == "analyst" ? "~/research/kestrel" : "~/research",
                by: "starter", at: ago(4320), words: "Allow reading ~/research/**"),
        ]
    }
}
