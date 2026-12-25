// Supporting sheets for Connectors: token paste, owner OAuth client credentials, and post-connect Attach to persona.
import CooeeFFI
import SwiftUI

internal struct ConnectorTokenSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let connector: ConnectorInfo
    let info: ConnectorSignInInfo
    @Bindable var model: SettingsModel

    @State private var token = ""
    @State private var saving = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Connect \(connector.label)").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            if let help = info.help, !help.isEmpty {
                Text(help).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
            SecureField("Paste access token", text: $token)
                .textFieldStyle(.plain)
                .ui(15, .regular, look)
                .padding(12)
                .surface(look, radius: 14, interactive: true)
            HStack {
                Spacer()
                ActionPill(title: "Cancel") { dismiss() }
                ActionPill(title: "Save token", prominent: true, disabled: saving || token.trimmingCharacters(in: .whitespaces).isEmpty) {
                    saving = true
                    Task {
                        let ok = await model.submitConnectorToken(name: connector.name, flow: info.flow, value: token)
                        saving = false
                        if ok { dismiss() }
                    }
                }
            }
        }
        .padding(24)
        .presentationDetents([.height(260)])
        .background(Backdrop())
    }
}

internal struct ConnectorClientSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let connector: ConnectorInfo
    @Bindable var model: SettingsModel

    @State private var clientId = ""
    @State private var clientSecret = ""
    @State private var saving = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("\(connector.label) OAuth client").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            Text("Optional: use your own OAuth client ID and secret instead of the default.")
                .ui(13, .regular, look).foregroundStyle(look.palette.mute)
            TextField("Client ID", text: $clientId)
                .textFieldStyle(.plain).ui(15, .regular, look)
                .padding(12).surface(look, radius: 14, interactive: true)
            SecureField("Client secret (optional)", text: $clientSecret)
                .textFieldStyle(.plain).ui(15, .regular, look)
                .padding(12).surface(look, radius: 14, interactive: true)
            HStack {
                Spacer()
                ActionPill(title: "Cancel") { dismiss() }
                ActionPill(title: "Save", prominent: true, disabled: saving || clientId.trimmingCharacters(in: .whitespaces).isEmpty) {
                    saving = true
                    Task {
                        let cleanSecret = clientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
                        let ok = await model.saveConnectorClient(
                            name: connector.name, id: clientId.trimmingCharacters(in: .whitespacesAndNewlines),
                            secret: cleanSecret.isEmpty ? nil : cleanSecret)
                        saving = false
                        if ok { dismiss() }
                    }
                }
            }
        }
        .padding(24)
        .presentationDetents([.height(310)])
        .background(Backdrop())
    }
}

/// Post-connect prompt: `Attach it to a persona`.
internal struct AttachConnectorSheet: View {
    @Environment(\.look) private var look
    let connectorName: String
    let service: PanelService?
    let onDone: () -> Void

    @State private var personas: [PersonaDetail] = []
    @State private var attached: Set<String> = []

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Attach it to a persona").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
                Spacer()
                ActionPill(title: "Done", prominent: true, action: onDone)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 14)
            SettingsPage(maxWidth: 480) {
                GroupCard("Personas") {
                    ForEach(Array(personas.enumerated()), id: \.element.id) { idx, persona in
                        if idx > 0 { Hairline() }
                        HStack(spacing: 12) {
                            BirdView(bird: persona.bird, mood: .idle, size: 34)
                            Text(persona.name).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                            Spacer()
                            Toggle("", isOn: Binding(
                                get: { attached.contains(persona.id) },
                                set: { enable in toggle(persona, enable: enable) }
                            ))
                            .labelsHidden()
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                    }
                }
            }
        }
        .background(Backdrop())
        .task {
            guard let service else { return }
            if let list = try? await service.personas() {
                personas = list
                attached = Set(list.filter { $0.mcp.contains { $0.server == connectorName } }.map(\.id))
            }
        }
    }

    private func toggle(_ persona: PersonaDetail, enable: Bool) {
        if enable { attached.insert(persona.id) } else { attached.remove(persona.id) }
        Task {
            guard let service else { return }
            var picks = persona.mcp.filter { $0.server != connectorName }
            if enable {
                let saved = persona.mcp.first { $0.server == connectorName }
                picks.append(saved ?? ConnectorPick(server: connectorName, account: nil))
            }
            _ = try? await service.setPersonaConnectors(personaId: persona.id, picks: picks)
        }
    }
}
