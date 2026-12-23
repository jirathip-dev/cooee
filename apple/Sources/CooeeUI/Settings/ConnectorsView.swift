// Settings › Connectors (`docs/design/connectors`): Connected servers (with amber `needs sign-in` state),
// Reviewed catalogue, Add by URL sheet, and drill-in to `ConnectorEntryView`.
import CooeeFFI
import SwiftUI

public struct ConnectorsView: View {
    @Environment(\.look) private var look
    @Bindable var model: SettingsModel
    let service: PanelService?

    @State private var selectedName: String?
    @State private var showAddURL = false
    @State private var customURL = ""

    public init(model: SettingsModel, service: PanelService?) {
        self.model = model
        self.service = service
    }

    private var selectedConnector: (info: ConnectorInfo, added: Bool)? {
        guard let selectedName else { return nil }
        if let c = model.connectors.connectors.first(where: { $0.name == selectedName }) { return (c, true) }
        if let c = model.connectors.catalogue.first(where: { $0.name == selectedName }) { return (c, false) }
        return nil
    }

    public var body: some View {
        Group {
            if let current = selectedConnector {
                ConnectorEntryView(
                    connector: current.info,
                    isAdded: current.added,
                    model: model,
                    service: service,
                    onBack: { selectedName = nil }
                )
            } else {
                listBody
            }
        }
        .task { await model.loadConnectors() }
        .onChange(of: model.attachAfterConnect) { _, next in
            if let next, selectedName == nil { selectedName = next }
        }
        .sheet(isPresented: $showAddURL) { addByURLSheet.environment(\.look, look) }
    }

    private var listBody: some View {
        SettingsPage {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Connectors").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
                    Text("MCP servers your personas can use.").ui(13, .regular, look).foregroundStyle(look.palette.mute)
                }
                Spacer()
                ActionPill(title: "Add by URL", symbol: "plus") { showAddURL = true }
            }
            if !model.connectors.connectors.isEmpty {
                GroupCard("Connected") {
                    ForEach(Array(model.connectors.connectors.enumerated()), id: \.element.name) { idx, item in
                        if idx > 0 { Hairline() }
                        Button { selectedName = item.name } label: {
                            connectorRow(item, added: true)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            if !model.connectors.catalogue.isEmpty {
                GroupCard("Reviewed catalogue") {
                    ForEach(Array(model.connectors.catalogue.enumerated()), id: \.element.name) { idx, item in
                        if idx > 0 { Hairline() }
                        Button { selectedName = item.name } label: {
                            connectorRow(item, added: false)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            if let problem = model.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
            }
        }
    }

    private func connectorRow(_ item: ConnectorInfo, added: Bool) -> some View {
        let needsSignIn = added && item.needsSignIn
        let badge: (String, Color)? = if needsSignIn {
            ("needs sign-in", look.palette.amber)
        } else if added && !item.requiresSignIn {
            ("Ready", look.palette.green)
        } else if added {
            ("\(item.accounts.count) \(item.accounts.count == 1 ? "account" : "accounts")", look.palette.green)
        } else if item.reviewed {
            ("Reviewed", look.palette.mute)
        } else {
            nil
        }
        return SettingRow(
            symbol: "puzzlepiece.extension",
            symbolColor: needsSignIn ? look.palette.amber : look.palette.lead,
            title: item.label,
            subtitle: item.subtitleLine,
            badge: badge)
    }

    private var addByURLSheet: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Add connector by URL").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            Text("Enter a reviewed connector name or MCP server URL.")
                .ui(13, .regular, look).foregroundStyle(look.palette.mute)
            TextField("https://mcp.example.com", text: $customURL)
                .textFieldStyle(.plain)
                .ui(15, .regular, look)
                .padding(12)
                .surface(look, radius: 14, interactive: true)
            HStack {
                Spacer()
                ActionPill(title: "Cancel") { showAddURL = false }
                ActionPill(title: "Add", prominent: true, disabled: customURL.trimmingCharacters(in: .whitespaces).isEmpty) {
                    let target = customURL.trimmingCharacters(in: .whitespacesAndNewlines)
                    showAddURL = false
                    customURL = ""
                    Task { await model.addConnector(target) }
                }
            }
        }
        .padding(24)
        .presentationDetents([.height(240)])
        .background(Backdrop())
    }
}
