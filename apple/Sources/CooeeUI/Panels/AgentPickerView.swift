// Agent & Model Picker (`docs/design/agent-picker`): Mac uses a left icon rail (active plans, divider, Signed out)
// beside amber gap lines + search + model list with Cancel/Done; iPhone uses a sheet `<Name>'s model` with top plan
// chips, signed-out `Sign in to use` rows, amber gap lines, search and model list.
import CooeeFFI
import SwiftUI

public struct AgentPickerView: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.dismiss) private var dismiss

    let personaName: String
    let agents: [AgentOption]
    let models: [ModelOffer]
    let onPick: (String, String?, String) -> Void
    let onSignIn: () -> Void

    @State private var chosenAgent: String
    @State private var chosenAccount: String?
    @State private var chosenModel: String
    @State private var query = ""

    public init(
        personaName: String,
        selectedAgent: String,
        selectedAccount: String?,
        selectedModel: String,
        agents: [AgentOption],
        models: [ModelOffer],
        onPick: @escaping (String, String?, String) -> Void,
        onSignIn: @escaping () -> Void
    ) {
        self.personaName = personaName
        self.agents = agents
        self.models = models
        self.onPick = onPick
        self.onSignIn = onSignIn
        _chosenAgent = State(initialValue: selectedAgent)
        _chosenAccount = State(initialValue: selectedAccount)
        _chosenModel = State(initialValue: selectedModel)
    }

    private var plans: (active: [AgentPlan], signedOut: [AgentPlan]) {
        buildAgentPlans(agents: agents, models: models)
    }

    private var activePlan: AgentPlan? {
        plans.active.first { $0.agent.id == chosenAgent && ($0.account == chosenAccount || chosenAccount == nil) }
            ?? plans.active.first { $0.agent.id == chosenAgent }
            ?? plans.active.first
    }

    private var filteredModels: [ModelEntry] {
        guard let plan = activePlan else { return [] }
        let offer = models.first {
            $0.agent == plan.agent.id && (plan.account == nil || $0.account == plan.account)
        }
        let entries = offer?.models ?? []
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return entries }
        return entries.filter { $0.name.lowercased().contains(q) || $0.id.lowercased().contains(q) }
    }

    public var body: some View {
        VStack(spacing: 0) {
            header
            Hairline(inset: 0)
            if width == .compact {
                compactLayout
            } else {
                wideLayout
            }
        }
        .background(Backdrop())
        #if os(macOS)
            .frame(minWidth: 560, minHeight: 420)
        #endif
    }

    private var header: some View {
        HStack {
            ActionPill(title: "Cancel") { dismiss() }
            Spacer()
            Text("\(personaName)'s model").ui(17, .semibold, look).foregroundStyle(look.palette.foreground)
            Spacer()
            ActionPill(title: "Done", prominent: true) {
                if let plan = activePlan {
                    onPick(plan.agent.id, plan.account, chosenModel)
                }
                dismiss()
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }

    private var wideLayout: some View {
        HStack(spacing: 0) {
            rail
                .frame(width: 200)
            Rectangle().fill(look.palette.edge).frame(width: 1)
            rightPane
        }
    }

    private var rail: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(plans.active) { plan in
                    railRow(plan)
                }
                if !plans.signedOut.isEmpty {
                    Text("Signed out")
                        .ui(11, .semibold, look)
                        .foregroundStyle(look.palette.mute)
                        .padding(.horizontal, 12)
                        .padding(.top, 14)
                        .padding(.bottom, 4)
                    ForEach(plans.signedOut) { plan in
                        Button(action: onSignIn) {
                            HStack(spacing: 8) {
                                Image(systemName: plan.symbol).font(.system(size: 14)).foregroundStyle(look.palette.mute)
                                Text(plan.shortName).ui(14, .regular, look).foregroundStyle(look.palette.mute)
                                Spacer()
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .padding(10)
        }
    }

    private func railRow(_ plan: AgentPlan) -> some View {
        let selected = activePlan?.id == plan.id
        return Button {
            selectPlan(plan)
        } label: {
            HStack(spacing: 8) {
                Image(systemName: plan.symbol)
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(selected ? look.palette.lead : look.palette.mute)
                    .frame(width: 20)
                Text(plan.title)
                    .ui(14, selected ? .semibold : .regular, look)
                    .foregroundStyle(selected ? look.palette.foreground : look.palette.mute)
                    .lineLimit(1)
                Spacer()
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 9)
            .background(
                selected ? look.palette.lead.opacity(look.palette.dark ? 0.2 : 0.12) : .clear,
                in: RoundedRectangle(cornerRadius: look.radius(10)))
        }
        .buttonStyle(.plain)
    }

    private var compactLayout: some View {
        SettingsPage(maxWidth: 520) {
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    ForEach(plans.active) { plan in
                        let selected = activePlan?.id == plan.id
                        ActionPill(title: plan.title, symbol: plan.symbol, prominent: selected) {
                            selectPlan(plan)
                        }
                    }
                }
            }
            .scrollIndicators(.hidden)
            modelPaneContent
            if !plans.signedOut.isEmpty {
                GroupCard("Signed out") {
                    ForEach(Array(plans.signedOut.enumerated()), id: \.element.id) { idx, plan in
                        if idx > 0 { Hairline() }
                        SignedOutPlanRow(plan: plan, onSignIn: onSignIn)
                    }
                }
            }
        }
    }

    private var rightPane: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 14) {
                modelPaneContent
            }
            .padding(16)
        }
    }

    @ViewBuilder private var modelPaneContent: some View {
        if let plan = activePlan {
            AgentGapBanner(gaps: plan.agent.gaps)
        }
        AgentSearchBar(query: $query)
        GroupCard {
            ModelRowView(name: "Default", isDefault: true, selected: chosenModel.isEmpty) {
                chosenModel = ""
            }
            ForEach(filteredModels, id: \.id) { entry in
                Hairline()
                ModelRowView(name: entry.name, isDefault: false, selected: chosenModel == entry.id) {
                    chosenModel = entry.id
                }
            }
        }
    }

    private func selectPlan(_ plan: AgentPlan) {
        if chosenAgent != plan.agent.id { chosenModel = "" }
        chosenAgent = plan.agent.id
        chosenAccount = plan.account
    }
}
