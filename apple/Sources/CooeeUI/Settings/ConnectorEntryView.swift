// Connector detail entry page (`docs/design/connectors`): provenance, `What leaves this Mac`, `Tools` grouped into
// Read / Write / Never, Accounts, `Connect` (OAuth via ASWebAuthenticationSession / token paste / owner client),
// post-connect `Attach it to a persona`, and `Remove` confirm.
import AuthenticationServices
import CooeeFFI
import SwiftUI

internal struct ConnectorEntryView: View {
    @Environment(\.look) private var look
    @Environment(\.webAuthenticationSession) private var webAuthenticationSession
    let connector: ConnectorInfo
    let isAdded: Bool
    @Bindable var model: SettingsModel
    let service: PanelService?
    let onBack: () -> Void

    private enum ConnectorSheet: Identifiable {
        case token
        case client
        case attach(String)

        var id: String {
            switch self {
            case .token: "token"
            case .client: "client"
            case .attach(let name): "attach-\(name)"
            }
        }
    }

    @State private var activeSheet: ConnectorSheet?
    @State private var confirmRemove = false

    var body: some View {
        SettingsPage {
            header
            provenanceCard
            leavesCard
            toolsCard
            if isAdded, connector.requiresSignIn { accountsCard }
            actionsRow
            if let problem = model.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
            }
        }
        .sheet(item: $activeSheet, onDismiss: presentPendingAttach) { sheet in
            sheetBody(sheet).environment(\.look, look)
        }
        .onAppear {
            if model.attachAfterConnect == connector.name, activeSheet == nil { presentPendingAttach() }
        }
        .onChange(of: model.attachAfterConnect) { _, next in
            if next != nil, activeSheet == nil { presentPendingAttach() }
        }
        .confirmationDialog("Remove \(connector.label)?", isPresented: $confirmRemove, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                Task {
                    await model.removeConnector(connector.name)
                    onBack()
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Its accounts will be signed out and detached from personas.")
        }
    }

    @ViewBuilder private func sheetBody(_ sheet: ConnectorSheet) -> some View {
        switch sheet {
        case .token:
            if let active = model.activeSignIn, active.name == connector.name {
                ConnectorTokenSheet(connector: connector, info: active.info, model: model)
            }
        case .client:
            ConnectorClientSheet(connector: connector, model: model)
        case .attach(let name):
            AttachConnectorSheet(connectorName: name, service: service) {
                activeSheet = nil
            }
        }
    }

    private func presentPendingAttach() {
        guard let next = model.attachAfterConnect else { return }
        model.attachAfterConnect = nil
        activeSheet = .attach(next)
    }

    private var header: some View {
        HStack(spacing: 10) {
            ActionPill(title: "Back", symbol: "chevron.left", action: onBack)
            Spacer()
            if isAdded, !connector.requiresSignIn { BadgePill(text: "Ready", tone: look.palette.green) }
            if connector.reviewed { BadgePill(text: "Reviewed", tone: look.palette.green) }
        }
    }

    private var provenanceCard: some View {
        GroupCard {
            VStack(alignment: .leading, spacing: 6) {
                Text(connector.label).ui(20, .bold, look).foregroundStyle(look.palette.foreground)
                if !connector.subtitleLine.isEmpty {
                    Text(connector.subtitleLine)
                        .ui(13, .regular, look).foregroundStyle(look.palette.mute)
                }
                if let checked = connector.checked, !checked.isEmpty {
                    Text("Reviewed \(checked) · Auth: \(connector.auth.uppercased())")
                        .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                } else if !connector.requiresSignIn {
                    Text("No sign-in required")
                        .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                }
            }
            .padding(14)
        }
    }

    private var leavesCard: some View {
        GroupCard("What leaves this Mac") {
            Text(connector.leaves.isEmpty ? "Only the tool arguments your personas send." : connector.leaves)
                .ui(14, .regular, look)
                .foregroundStyle(look.palette.foreground)
                .padding(14)
        }
    }

    private var toolsCard: some View {
        GroupCard("Tools") {
            VStack(alignment: .leading, spacing: 0) {
                toolBucket("Read", items: connector.tools.read, tone: look.palette.green)
                if !connector.tools.write.isEmpty {
                    Hairline()
                    toolBucket("Write", items: connector.tools.write, tone: look.palette.amber)
                }
                if !connector.tools.never.isEmpty {
                    Hairline()
                    toolBucket("Never allowed", items: connector.tools.never, tone: look.palette.red)
                }
            }
        }
    }

    private func toolBucket(_ label: String, items: [String], tone: Color) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            BadgePill(text: label, tone: tone)
            Text(items.isEmpty ? "None" : items.joined(separator: ", "))
                .ui(13, .regular, look)
                .foregroundStyle(items.isEmpty ? look.palette.mute : look.palette.foreground)
        }
        .padding(14)
    }

    private var accountsCard: some View {
        GroupCard("Accounts") {
            if connector.accounts.isEmpty {
                Text("Not connected yet.").ui(14, .regular, look).foregroundStyle(look.palette.mute).padding(14)
            } else {
                ForEach(Array(connector.accounts.enumerated()), id: \.element.name) { idx, account in
                    if idx > 0 { Hairline() }
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 6) {
                                Text(account.name).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
                                BadgePill(
                                    text: account.state == "signed_in" ? "Ready" : "Needs sign-in",
                                    tone: account.state == "signed_in" ? look.palette.green : look.palette.amber)
                            }
                            if let why = account.why, !why.isEmpty {
                                Text(why).ui(12, .regular, look).foregroundStyle(look.palette.amber)
                            }
                            if !account.personas.isEmpty {
                                Text("Used by \(account.personas.joined(separator: ", "))")
                                    .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                            }
                        }
                        Spacer()
                        ActionPill(title: "Sign out", tint: look.palette.mute) {
                            Task { await model.signOutConnector(name: connector.name, account: account.name) }
                        }
                    }
                    .padding(14)
                }
            }
        }
    }

    private var actionsRow: some View {
        HStack(spacing: 10) {
            if !isAdded {
                ActionPill(title: "Add connector", symbol: "plus", prominent: true, disabled: model.busy) {
                    Task { await model.addConnector(connector.name) }
                }
            } else {
                if connector.requiresSignIn {
                    ActionPill(title: "Connect", symbol: "link", prominent: true, disabled: model.busy) {
                        connect()
                    }
                    if connector.auth == "oauth" {
                        ActionPill(title: "OAuth client") { activeSheet = .client }
                    }
                } else {
                    ActionPill(title: "Attach to persona", symbol: "person.badge.plus", prominent: true) {
                        activeSheet = .attach(connector.name)
                    }
                }
                Spacer()
                ActionPill(title: "Remove", tint: look.palette.red) { confirmRemove = true }
            }
        }
    }

    private func connect() {
        guard connector.requiresSignIn else { return }
        Task {
            guard let info = await model.startConnectorSignIn(name: connector.name, account: "default") else { return }
            if connector.auth == "token" || info.open == nil {
                activeSheet = .token
            } else if let open = info.open, let url = URL(string: open) {
                await authenticateOAuth(url: url, scheme: info.until ?? "cooee", flow: info.flow)
            }
        }
    }

    private func authenticateOAuth(url: URL, scheme: String, flow: String) async {
        do {
            let callbackURL = try await webAuthenticationSession.authenticate(
                using: url,
                callback: .customScheme(scheme),
                preferredBrowserSession: .shared,
                additionalHeaderFields: [:]
            )
            let resolvedFlow = SurfaceRoute.connectorFlow(from: callbackURL) ?? flow
            await model.completeConnectorFlow(flow: resolvedFlow)
        } catch ASWebAuthenticationSessionError.canceledLogin {
            model.cancelConnectorSignIn()
        } catch {
            model.failConnectorSignIn(error.localizedDescription)
        }
    }
}
