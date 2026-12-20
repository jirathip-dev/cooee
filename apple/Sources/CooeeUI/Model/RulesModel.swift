// Per-persona approval rules & permission mode model (`docs/design/rules`): rules ordered strictest first
// (deny > ask > allow), agent gap flags ("· <Agent> never asks for this"), add/remove, and Anything else mode.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class RulesModel {
    public var rules: [RuleItem] = []
    public var asksMode: AsksModeKind = .risky
    public var gaps: [AgentGap] = []
    public var agentName: String = ""
    public var loading = false
    public var problem: String?
    public var addError: String?

    @ObservationIgnored private let service: PanelService?
    public let personaId: String
    public let personaName: String

    public init(personaId: String, personaName: String, agent: AgentOption? = nil, service: PanelService?) {
        self.personaId = personaId
        self.personaName = personaName
        self.gaps = agent?.gaps ?? []
        self.agentName = agent?.name ?? agent?.id ?? ""
        self.service = service
    }

    public func load() async {
        guard let service else { return }
        loading = rules.isEmpty
        defer { loading = false }
        do {
            async let r = service.rules(personaId: personaId)
            async let m = service.asksMode(personaId: personaId)
            let (rows, mode) = try await (r, m)
            rules = Self.sortStrictestFirst(rows)
            asksMode = mode
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    @discardableResult
    public func add(effect: RuleEffectKind, kind: Kind, pattern: String, folder: String?) async -> Bool {
        guard let service else { return false }
        addError = nil
        let cleanFolder = folder?.trimmingCharacters(in: .whitespacesAndNewlines)
        let input = NewRuleInput(
            effect: effect, kind: kind, pattern: pattern.trimmingCharacters(in: .whitespacesAndNewlines),
            folder: (cleanFolder?.isEmpty == false) ? cleanFolder : nil)
        do {
            let saved = try await service.addRule(personaId: personaId, rule: input)
            rules = Self.sortStrictestFirst([saved] + rules)
            return true
        } catch {
            addError = error.localizedDescription
            return false
        }
    }

    public func remove(_ rule: RuleItem) async {
        guard let service else { return }
        do {
            try await service.removeRule(personaId: personaId, ruleId: rule.id)
            rules.removeAll { $0.id == rule.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func setAsksMode(_ mode: AsksModeKind) async {
        guard let service else { return }
        let previous = asksMode
        asksMode = mode
        do {
            asksMode = try await service.setAsksMode(personaId: personaId, mode: mode)
            problem = nil
        } catch {
            asksMode = previous
            problem = error.localizedDescription
        }
    }

    /// Returns the amber gap caveat when the persona's current agent never asks for `rule.kind`.
    public func gapNote(for rule: RuleItem) -> String? {
        guard gaps.contains(where: { $0.kind == rule.kind }) else { return nil }
        let who = agentName.isEmpty ? "This agent" : agentName
        return "\(who) never asks for this"
    }

    /// Strictest first: deny (0) > ask (1) > allow (2), preserving server order within each tier.
    public static func sortStrictestFirst(_ rows: [RuleItem]) -> [RuleItem] {
        rows.enumerated()
            .sorted { a, b in
                let ra = rank(a.element.effect)
                let rb = rank(b.element.effect)
                return ra != rb ? ra < rb : a.offset < b.offset
            }
            .map(\.element)
    }

    private static func rank(_ effect: RuleEffectKind) -> Int {
        switch effect {
        case .deny: 0
        case .ask: 1
        case .allow: 2
        }
    }
}
