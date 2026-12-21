// Persona Panel (`docs/design/persona-panel`): full-height sheet on iPhone, toggleable 360-pt right column on Mac/iPad.
// No Screen/Sites section (cut in #1037). Sections: Header (bird, name, model chip), Terminal preview (when running),
// Routines (header + Add; empty shows no prose), Skills + library, Connectors strip, Rules link, pinned bottom bar.
import CooeeFFI
import SwiftUI

public struct PersonaPanelView: View {
    @Environment(\.look) private var look
    @Bindable var model: PersonaPanelModel
    let service: PanelService?
    let onNewChat: (PersonaDetail) -> Void
    let onOpenTerminal: () -> Void
    let onOpenSignIns: () -> Void
    let onChanged: () -> Void
    var onClose: (() -> Void)?

    private enum PanelSheet: String, Identifiable {
        case edit, agentPicker, memory, rules, connectors
        var id: String { rawValue }
    }

    @State private var sheet: PanelSheet?
    @State private var nextSheet: PanelSheet?
    @State private var openSignInsAfterSheet = false

    public init(
        model: PersonaPanelModel,
        service: PanelService?,
        onNewChat: @escaping (PersonaDetail) -> Void,
        onOpenTerminal: @escaping () -> Void,
        onOpenSignIns: @escaping () -> Void,
        onChanged: @escaping () -> Void,
        onClose: (() -> Void)? = nil
    ) {
        self.model = model
        self.service = service
        self.onNewChat = onNewChat
        self.onOpenTerminal = onOpenTerminal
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
                onOpenAgentPicker: { nextSheet = .agentPicker; sheet = nil },
                onOpenRules: { nextSheet = .rules; sheet = nil }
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
                onSignIn: { openSignInsAfterSheet = true; sheet = nil }
            )
        case .memory:
            MemorySheet(model: model)
        case .rules:
            if let rules = model.rulesModel {
                RulesView(model: rules)
            }
        case .connectors:
            PersonaConnectorsView(model: model)
        }
    }

    private func presentSheet(_ target: PanelSheet) {
        if target == .rules {
            guard model.openRules(service: service) != nil else { return }
        }
        sheet = target
    }

    private func runNextSheet() {
        if sheet != .rules {
            model.clearRules()
        }
        if let next = nextSheet {
            nextSheet = nil
            presentSheet(next)
        } else if openSignInsAfterSheet {
            openSignInsAfterSheet = false
            onOpenSignIns()
        }
    }

    private var scrollBody: some View {
        SettingsPage(maxWidth: 520) {
            if let panel = model.panel {
                header(panel.persona)
                if let shell = model.terminals.first { terminalPreview(shell) }
                routinesSection(panel)
                skillsSection(panel)
                connectorsSection(panel.persona)
                rulesRow(panel.persona)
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

    private func terminalPreview(_ shell: TerminalShellInfo) -> some View {
        GroupCard("Terminal", trailing: "Open", trailingAction: onOpenTerminal) {
            Button(action: onOpenTerminal) {
                HStack(spacing: 10) {
                    Image(systemName: "terminal")
                        .foregroundStyle(look.palette.green)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(shell.name).ui(14, .semibold, look).foregroundStyle(look.palette.foreground)
                        Text(shell.cmd).ui(12, .regular, look).foregroundStyle(look.palette.mute).lineLimit(1)
                    }
                    Spacer()
                    BadgePill(text: shell.owner ? "shell" : "read-only", tone: shell.owner ? look.palette.green : look.palette.mute)
                }
                .padding(14)
            }
            .buttonStyle(.plain)
        }
    }

    private func routinesSection(_ panel: PersonaPanelData) -> some View {
        let teachRoutine = panel.teach.first { $0.action == "routine" }
        return GroupCard("Routines", trailing: "+ Add", trailingAction: {
            if let teachRoutine { Task { await model.teach(teachRoutine) } }
        }) {
            ForEach(Array(panel.routines.enumerated()), id: \.element.id) { idx, routine in
                if idx > 0 { Hairline() }
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(routine.name).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                        Text(routine.next ?? routine.when).ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    }
                    Spacer()
                    Toggle("", isOn: Binding(
                        get: { routine.on },
                        set: { _ in Task { await model.toggleRoutine(routine) } }
                    ))
                    .labelsHidden()
                    Button { Task { await model.deleteRoutine(routine) } } label: {
                        Image(systemName: "trash").font(.system(size: 13)).foregroundStyle(look.palette.mute)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Delete routine")
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
            }
        }
    }

    private func skillsSection(_ panel: PersonaPanelData) -> some View {
        let teachSkill = panel.teach.first { $0.action == "skill" }
        return GroupCard("Skills", trailing: teachSkill == nil ? nil : "Teach", trailingAction: {
            if let teachSkill { Task { await model.teach(teachSkill) } }
        }) {
            ForEach(Array(panel.skills.enumerated()), id: \.element.name) { idx, skill in
                if idx > 0 { Hairline() }
                VStack(alignment: .leading, spacing: 2) {
                    Text(skill.name).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                    if !skill.description.isEmpty {
                        Text(skill.description).ui(12, .regular, look).foregroundStyle(look.palette.mute).lineLimit(2)
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
            }
            if !panel.library.isEmpty {
                if !panel.skills.isEmpty { Hairline() }
                ForEach(Array(panel.library.enumerated()), id: \.element.name) { idx, skill in
                    if idx > 0 { Hairline() }
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(skill.name).ui(14, .medium, look).foregroundStyle(look.palette.mute)
                            Text(skill.description).ui(12, .regular, look).foregroundStyle(look.palette.mute).lineLimit(1)
                        }
                        Spacer()
                        ActionPill(title: "Add") { Task { await model.addLibrarySkill(skill) } }
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                }
            }
        }
    }

    private func connectorsSection(_ persona: PersonaDetail) -> some View {
        GroupCard("Connectors", trailing: "Manage", trailingAction: { sheet = .connectors }) {
            Button { sheet = .connectors } label: {
                if persona.mcp.isEmpty {
                    SettingRow(symbol: "puzzlepiece.extension", title: "Attach connectors", subtitle: "None attached")
                } else {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(Array(persona.mcp.enumerated()), id: \.offset) { idx, pick in
                            if idx > 0 { Hairline() }
                            SettingRow(
                                symbol: "puzzlepiece.extension",
                                title: pick.server.capitalized,
                                subtitle: pick.account)
                        }
                    }
                }
            }
            .buttonStyle(.plain)
        }
    }

    private func rulesRow(_ persona: PersonaDetail) -> some View {
        GroupCard {
            Button { presentSheet(.rules) } label: {
                SettingRow(symbol: "checkmark.shield", title: "\(persona.name)'s rules", subtitle: "Allow, ask & deny")
            }
            .buttonStyle(.plain)
        }
    }

    private var bottomBar: some View {
        let count = model.panel?.notes.count ?? 0
        return HStack(spacing: 6) {
            ActionPill(title: "Edit", symbol: "pencil") {
                model.beginEdit()
                sheet = .edit
            }
            ActionPill(title: "New chat", symbol: "plus.bubble") {
                if let p = model.panel?.persona { onNewChat(p) }
            }
            Spacer(minLength: 4)
            ActionPill(title: "Memory · \(count)", symbol: "brain") { sheet = .memory }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }
}
