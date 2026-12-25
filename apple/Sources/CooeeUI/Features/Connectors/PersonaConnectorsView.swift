// Per-persona connectors picker opened from the Persona Panel's Connectors strip.
import CooeeFFI
import SwiftUI

internal struct PersonaConnectorsView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var model: PersonaPanelModel

    @State private var picks: [ConnectorPick] = []
    @State private var saving = false

    private var available: [ConnectorInfo] { model.connectors?.connectors ?? [] }
    private var name: String { model.panel?.persona.name ?? "Persona" }

    var body: some View {
        VStack(spacing: 0) {
            header
            Hairline(inset: 0)
            SettingsPage(maxWidth: 500) {
                if available.isEmpty {
                    GroupCard {
                        Text("No connectors are connected yet. Connect a server in Settings › Connectors first.")
                            .ui(14, .regular, look).foregroundStyle(look.palette.mute).padding(14)
                    }
                } else {
                    GroupCard("Available connectors") {
                        ForEach(Array(available.enumerated()), id: \.element.name) { idx, connector in
                            if idx > 0 { Hairline() }
                            connectorToggle(connector)
                        }
                    }
                }
            }
        }
        .background(Backdrop())
        .onAppear { picks = model.panel?.persona.mcp ?? [] }
    }

    private var header: some View {
        HStack {
            ActionPill(title: "Cancel") { dismiss() }
            Spacer()
            Text("\(name)'s connectors").ui(17, .semibold, look).foregroundStyle(look.palette.foreground)
            Spacer()
            ActionPill(title: "Save", prominent: true, disabled: saving) {
                saving = true
                Task {
                    await model.setConnectors(picks)
                    saving = false
                    dismiss()
                }
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }

    private func connectorToggle(_ connector: ConnectorInfo) -> some View {
        let attached = picks.first { $0.server == connector.name }
        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(connector.label).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
                    Text(connector.host).ui(12, .regular, look).foregroundStyle(look.palette.mute)
                }
                Spacer()
                Toggle("", isOn: Binding(
                    get: { attached != nil },
                    set: { on in
                        picks.removeAll { $0.server == connector.name }
                        if on {
                            let saved = model.panel?.persona.mcp.first { $0.server == connector.name }
                            picks.append(
                                saved ?? ConnectorPick(server: connector.name, account: connector.accounts.first?.name))
                        }
                    }
                ))
                .labelsHidden()
            }
            if let current = attached, connector.accounts.count > 1 {
                HStack(spacing: 6) {
                    ForEach(connector.accounts, id: \.name) { account in
                        ActionPill(title: account.name, prominent: current.account == account.name) {
                            picks.removeAll { $0.server == connector.name }
                            picks.append(
                                ConnectorPick(server: connector.name, account: account.name, tools: current.tools))
                        }
                    }
                }
            }
        }
        .padding(14)
    }
}
