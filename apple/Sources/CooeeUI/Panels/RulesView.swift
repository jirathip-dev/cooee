// Per-persona Rules view (`docs/design/rules`): strictest first (deny > ask > allow), kind symbol tinted by effect
// (Terminal `[allow]`/`[ask]`/`[deny]`), origin, amber `· <Agent> never asks for this`, remove + confirm sheet,
// `Add a rule` sheet, and `Anything else` permission mode picker.
import CooeeFFI
import SwiftUI

public struct RulesView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var model: RulesModel

    @State private var showAdd = false
    @State private var pendingRemove: RuleItem?
    @State private var hoveredRuleId: String?

    public init(model: RulesModel) {
        self.model = model
    }

    public var body: some View {
        VStack(spacing: 0) {
            header
            Hairline(inset: 0)
            SettingsPage {
                rulesSection
                anythingElseSection
                if let problem = model.problem {
                    Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
                }
            }
        }
        .background(Backdrop())
        #if os(macOS)
            .frame(minWidth: 520, minHeight: 460)
        #endif
        .task { await model.load() }
        .sheet(isPresented: $showAdd) {
            RuleAddSheet(model: model).environment(\.look, look)
        }
        .confirmationDialog("Remove this rule?", isPresented: Binding(
            get: { pendingRemove != nil },
            set: { if !$0 { pendingRemove = nil } }
        ), titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                if let rule = pendingRemove {
                    pendingRemove = nil
                    Task { await model.remove(rule) }
                }
            }
            Button("Cancel", role: .cancel) { pendingRemove = nil }
        } message: {
            Text("The next request it matches asks you on a card again.")
        }
    }

    private var header: some View {
        HStack {
            Text("\(model.personaName)'s rules").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            Spacer()
            ActionPill(title: "Add a rule", symbol: "plus", prominent: true) { showAdd = true }
            ActionPill(title: "Done") { dismiss() }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }

    @ViewBuilder private var rulesSection: some View {
        if model.rules.isEmpty && !model.loading {
            GroupCard("Rules") {
                Text("No saved rules yet. Decisions you make with \"Always\" on a card appear here.")
                    .ui(14, .regular, look)
                    .foregroundStyle(look.palette.mute)
                    .padding(14)
            }
        } else {
            GroupCard("Rules · strictest first") {
                ForEach(Array(model.rules.enumerated()), id: \.element.id) { idx, rule in
                    if idx > 0 { Hairline() }
                    ruleRow(rule)
                }
            }
        }
    }

    private func ruleRow(_ rule: RuleItem) -> some View {
        let color = effectColor(rule.effect)
        let gapNote = model.gapNote(for: rule)
        return HStack(alignment: .top, spacing: 12) {
            if look.mode == .terminal {
                Text("[\(effectTag(rule.effect))]")
                    .ui(12, .semibold, look)
                    .foregroundStyle(color)
                    .padding(.top, 2)
            } else {
                Image(systemName: rule.kind.symbol)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(color)
                    .frame(width: 28, height: 28)
                    .background(color.opacity(look.palette.dark ? 0.18 : 0.12), in: RoundedRectangle(cornerRadius: 8))
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(rule.words).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                HStack(spacing: 4) {
                    Text(originLabel(rule)).ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    if let folder = rule.folder, !folder.isEmpty {
                        Text("· \(folder)").ui(12, .regular, look).foregroundStyle(look.palette.mute).lineLimit(1)
                    }
                }
                if let gapNote {
                    Text("· \(gapNote)").ui(12, .medium, look).foregroundStyle(look.palette.amber)
                }
            }
            Spacer(minLength: 8)
            Button { pendingRemove = rule } label: {
                Text(look.mode == .terminal ? "[remove]" : "Remove")
                    .ui(12, .semibold, look)
                    .foregroundStyle(look.palette.red)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
            }
            .buttonStyle(.plain)
            #if os(macOS)
                .opacity(hoveredRuleId == rule.id || look.still ? 1 : 0.35)
            #endif
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .contentShape(.rect)
        .onHover { inside in hoveredRuleId = inside ? rule.id : nil }
    }

    private var anythingElseSection: some View {
        GroupCard("Anything else") {
            asksOption(.all, title: "Ask for everything", detail: "Every action without a matching rule asks on a card.")
            Hairline()
            asksOption(.risky, title: "Ask only for risky actions", detail: "Reads and searches run quietly; writes, runs and network ask.")
            Hairline()
            asksOption(.skip, title: "Skip all asks", detail: "Allow actions without asking unless a Deny or Ask rule matches.")
        }
    }

    private func asksOption(_ mode: AsksModeKind, title: String, detail: String) -> some View {
        let selected = model.asksMode == mode
        return Button { Task { await model.setAsksMode(mode) } } label: {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).ui(15, selected ? .semibold : .regular, look).foregroundStyle(look.palette.foreground)
                    Text(detail).ui(12, .regular, look).foregroundStyle(look.palette.mute)
                }
                Spacer()
                if selected {
                    Image(systemName: "checkmark")
                        .font(.system(size: 13, weight: .bold))
                        .foregroundStyle(look.palette.lead)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }

    private func effectColor(_ effect: RuleEffectKind) -> Color {
        switch effect {
        case .allow: look.palette.green
        case .ask: look.palette.amber
        case .deny: look.palette.red
        }
    }

    private func effectTag(_ effect: RuleEffectKind) -> String {
        switch effect {
        case .allow: "allow"
        case .ask: "ask"
        case .deny: "deny"
        }
    }

    private func originLabel(_ rule: RuleItem) -> String {
        let date = PanelDates.shortDate(rule.at)
        switch rule.by {
        case "starter": return "starter rule"
        case "card": return date.isEmpty ? "from a card" : "from a card · \(date)"
        default: return date.isEmpty ? "added here" : "added here · \(date)"
        }
    }
}
