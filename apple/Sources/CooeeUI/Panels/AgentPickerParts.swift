// Agent Picker shared building blocks (`docs/design/agent-picker`): plan badges/icons, amber gap lines,
// search bar, model rows with `default` badge, and signed-out rows.
import CooeeFFI
import SwiftUI

internal struct AgentPlan: Identifiable, Hashable {
    let agent: AgentOption
    let account: String?
    var id: String { "\(agent.id)::\(account ?? "")" }

    var isSignedOut: Bool { agent.signIn == .signedOut }

    var title: String {
        let base = agent.name ?? agent.id.capitalized
        if let account, !account.isEmpty, account != "default" {
            return "\(base) · \(account)"
        }
        return base
    }

    var shortName: String { agent.name ?? agent.id.capitalized }

    var symbol: String {
        switch (agent.icon ?? agent.id).lowercased() {
        case "claude", "anthropic": "sparkle"
        case "codex", "openai": "chevron.left.forwardslash.chevron.right"
        case "gemini", "google": "sparkles"
        default: "cpu"
        }
    }
}

/// Builds signed-in and signed-out plans from `/agents` and `/models`.
internal func buildAgentPlans(agents: [AgentOption], models: [ModelOffer]) -> (active: [AgentPlan], signedOut: [AgentPlan]) {
    var active: [AgentPlan] = []
    var signedOut: [AgentPlan] = []
    for agent in agents {
        if agent.signIn == .signedOut {
            signedOut.append(AgentPlan(agent: agent, account: nil))
            continue
        }
        let accounts = Array(Set(models.filter { $0.agent == agent.id }.map(\.account))).sorted()
        if accounts.isEmpty {
            active.append(AgentPlan(agent: agent, account: nil))
        } else {
            for acc in accounts { active.append(AgentPlan(agent: agent, account: acc)) }
        }
    }
    return (active, signedOut)
}

internal struct AgentGapBanner: View {
    @Environment(\.look) private var look
    let gaps: [AgentGap]

    var body: some View {
        if !gaps.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(gaps.enumerated()), id: \.offset) { _, gap in
                    HStack(alignment: .top, spacing: 8) {
                        Text(look.mode == .terminal ? "!" : "⚠")
                            .ui(13, .bold, look)
                            .foregroundStyle(look.palette.amber)
                        Text(gap.words)
                            .ui(13, .medium, look)
                            .foregroundStyle(look.palette.amber)
                    }
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                look.palette.amber.opacity(look.palette.dark ? 0.14 : 0.10),
                in: RoundedRectangle(cornerRadius: look.radius(12)))
        }
    }
}

internal struct AgentSearchBar: View {
    @Environment(\.look) private var look
    @Binding var query: String

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").font(.system(size: 14)).foregroundStyle(look.palette.mute)
            StillField(placeholder: "Search models", text: $query, fontSize: 14)
            if !query.isEmpty {
                Button { query = "" } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(look.palette.mute)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .surface(look, radius: 12, interactive: true)
    }
}

internal struct ModelRowView: View {
    @Environment(\.look) private var look
    let name: String
    let isDefault: Bool
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Text(name).ui(15, selected ? .semibold : .regular, look).foregroundStyle(look.palette.foreground)
                if isDefault {
                    BadgePill(text: "default", tone: look.palette.mute)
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
}

internal struct SignedOutPlanRow: View {
    @Environment(\.look) private var look
    let plan: AgentPlan
    let onSignIn: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: plan.symbol)
                .font(.system(size: 15))
                .foregroundStyle(look.palette.mute)
                .frame(width: 24)
            VStack(alignment: .leading, spacing: 2) {
                Text(plan.shortName).ui(15, .medium, look).foregroundStyle(look.palette.mute)
                Text("Sign in to use").ui(12, .regular, look).foregroundStyle(look.palette.mute)
            }
            Spacer()
            ActionPill(title: "Sign in") { onSignIn() }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }
}
