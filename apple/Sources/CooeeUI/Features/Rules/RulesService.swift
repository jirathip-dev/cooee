import CooeeFFI
import Foundation

/// What a bot may do without asking.
public protocol RulesService: ChatService {
    func rules(personaId: String) async throws -> [RuleItem]
    func addRule(personaId: String, rule: NewRuleInput) async throws -> RuleItem
    func removeRule(personaId: String, ruleId: String) async throws
    func asksMode(personaId: String) async throws -> AsksModeKind
    func setAsksMode(personaId: String, mode: AsksModeKind) async throws -> AsksModeKind
}

extension CooeeClient: RulesService {}
