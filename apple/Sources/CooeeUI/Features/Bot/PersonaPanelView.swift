// The bot panel (`docs/design`): full-height sheet on iPhone, 360-pt right column on iPad.
// It draws the header and the bottom bar and lists the sections. Each section is a view in its feature's folder,
// with its own sheet and calls.
import CooeeFFI
import SwiftUI

public struct PersonaPanelView: View {
    @Environment(\.look) private var look
    @Bindable var model: PersonaPanelModel
    let onNewChat: (PersonaDetail) -> Void
    let onChanged: () -> Void
    let onRemoved: () -> Void
    var onClose: (() -> Void)?

    public init(
        model: PersonaPanelModel,
        onNewChat: @escaping (PersonaDetail) -> Void,
        onChanged: @escaping () -> Void,
        onRemoved: @escaping () -> Void,
        onClose: (() -> Void)? = nil
    ) {
        self.model = model
        self.onNewChat = onNewChat
        self.onChanged = onChanged
        self.onRemoved = onRemoved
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
        .sheet(item: $model.editor) { bot in
            BotSheetView(bot: bot).environment(\.look, look)
        }
    }

    private func edit() {
        Task { await model.edit(changed: onChanged, removed: onRemoved) }
    }

    private var scrollBody: some View {
        SettingsPage(maxWidth: 520) {
            if let panel = model.panel {
                header(panel.persona)
                RoutinesSection(model: model, panel: panel)
                SkillsSection(model: model, panel: panel)
                ConnectorsSection(model: model.connectors, bot: panel.persona.name)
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
                corner("pencil", "Edit", edit)
                Spacer()
                if let onClose { corner("xmark", "Close panel", onClose) }
            }
            BirdView(bird: persona.bird, mood: .idle, size: 80)
            Text(persona.name).ui(22, .semibold, look).foregroundStyle(look.palette.foreground)
            Button(action: edit) {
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
            if let warning = persona.warning {
                Text(warning)
                    .ui(13, .regular, look)
                    .foregroundStyle(look.palette.amber)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity)
    }

    private func corner(_ symbol: String, _ name: String, _ act: @escaping () -> Void) -> some View {
        Button(action: act) {
            Image(systemName: symbol).font(.system(size: 15, weight: .medium))
                .foregroundStyle(look.palette.foreground).roundGlass(look, size: 36)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name)
    }

    private var bottomBar: some View {
        HStack(spacing: 6) {
            ActionPill(title: "New chat", symbol: "plus.bubble") {
                if let p = model.panel?.persona { onNewChat(p) }
            }
            Spacer(minLength: 4)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }
}
