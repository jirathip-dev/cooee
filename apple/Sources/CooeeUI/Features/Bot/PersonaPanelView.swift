// The bot panel (`docs/design`): full-height sheet on iPhone, 360-pt right column on iPad.
// It draws the header and the bottom bar and lists the sections. Each section is a view in its feature's folder,
// with its own sheet and calls.
import CooeeFFI
import SwiftUI

public struct PersonaPanelView: View {
    @Environment(\.look) private var look
    @Bindable var model: PersonaPanelModel
    let onNewChat: (PersonaDetail) -> Void
    let onOpenSignIns: () -> Void
    let onChanged: () -> Void
    var onClose: (() -> Void)?

    private enum PanelSheet: String, Identifiable {
        case edit, agentPicker
        var id: String { rawValue }
    }

    private enum AfterSheet { case agentPicker, rules, signIns }

    @State private var sheet: PanelSheet?
    @State private var afterSheet: AfterSheet?

    public init(
        model: PersonaPanelModel,
        onNewChat: @escaping (PersonaDetail) -> Void,
        onOpenSignIns: @escaping () -> Void,
        onChanged: @escaping () -> Void,
        onClose: (() -> Void)? = nil
    ) {
        self.model = model
        self.onNewChat = onNewChat
        self.onOpenSignIns = onOpenSignIns
        self.onChanged = onChanged
        self.onClose = onClose
    }

    public var body: some View {
        VStack(spacing: 0) {
            scrollBody
            Hairline(inset: 0)
            bottomBar
        }
        .background(Backdrop())
        .task(id: model.personaId) { await model.load() }
        .sheet(item: $sheet, onDismiss: runNextSheet) { active in
            sheetBody(active).environment(\.look, look)
        }
    }

    @ViewBuilder private func sheetBody(_ active: PanelSheet) -> some View {
        switch active {
        case .edit:
            PersonaEditView(
                model: model,
                onSaved: onChanged,
                onDeleted: { onChanged(); onClose?() },
                onOpenAgentPicker: { afterSheet = .agentPicker; sheet = nil },
                onOpenRules: { afterSheet = .rules; sheet = nil }
            )
        case .agentPicker:
            AgentPickerView(
                personaName: model.panel?.persona.name ?? "Persona",
                selectedAgent: model.panel?.persona.agent ?? "",
                selectedAccount: model.panel?.persona.account,
                selectedModel: model.panel?.persona.model ?? "",
                agents: model.agents,
                models: model.models,
                onPick: { agent, account, pickedModel in
                    Task {
                        if await model.pickAgent(agent: agent, account: account, model: pickedModel) {
                            onChanged()
                        }
                    }
                },
                onSignIn: { afterSheet = .signIns; sheet = nil }
            )
        }
    }

    private func runNextSheet() {
        let next = afterSheet
        afterSheet = nil
        switch next {
        case .agentPicker: sheet = .agentPicker
        case .rules: model.openRules()
        case .signIns: onOpenSignIns()
        case nil: break
        }
    }

    private var scrollBody: some View {
        SettingsPage(maxWidth: 520) {
            if let panel = model.panel {
                header(panel.persona)
                RoutinesSection(model: model, panel: panel)
                SkillsSection(model: model, panel: panel)
                ConnectorsSection(model: model, persona: panel.persona)
                GroupCard {
                    RulesSection(model: model)
                    Hairline(inset: 0)
                    MemorySection(model: model.memory, name: panel.persona.name)
                }
            } else if model.loading {
                ProgressView().frame(maxWidth: .infinity).padding(.top, 48)
            }
            if let problem = model.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
            }
        }
    }

    private func header(_ persona: PersonaDetail) -> some View {
        VStack(spacing: 10) {
            HStack {
                Spacer()
                if let onClose {
                    Button(action: onClose) {
                        Image(systemName: "xmark")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(look.palette.mute)
                            .roundGlass(look, size: 32)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Close panel")
                }
            }
            BirdView(bird: persona.bird, mood: .idle, size: 80)
            Text(persona.name).ui(22, .semibold, look).foregroundStyle(look.palette.foreground)
            Button { sheet = .agentPicker } label: {
                HStack(spacing: 6) {
                    Text(model.modelLabel).ui(14, .medium, look).foregroundStyle(look.palette.foreground)
                    Image(systemName: "chevron.up.chevron.down")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(look.palette.mute)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 6)
                .surface(look, radius: 14, interactive: true)
            }
            .buttonStyle(.plain)
            if !persona.character.isEmpty {
                Text(persona.character)
                    .ui(13, .regular, look)
                    .foregroundStyle(look.palette.mute)
                    .multilineTextAlignment(.center)
                    .lineLimit(3)
            }
        }
        .frame(maxWidth: .infinity)
    }

    private var bottomBar: some View {
        HStack(spacing: 6) {
            ActionPill(title: "Edit", symbol: "pencil") {
                model.beginEdit()
                sheet = .edit
            }
            ActionPill(title: "New chat", symbol: "plus.bubble") {
                if let p = model.panel?.persona { onNewChat(p) }
            }
            Spacer(minLength: 4)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }
}
