// One connector in Settings: its accounts, what leaves the Mini, its tools, and the way to remove it.
import CooeeFFI
import SwiftUI

internal struct ConnectorEntryView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let name: String
    let model: ConnectorsModel

    private enum Sheet: String, Identifiable {
        case client, bots
        var id: String { rawValue }
    }

    @State private var sheet: Sheet?
    @State private var leaving: ConnectorAccountInfo?
    @State private var removing = false
    @State private var naming = false
    @State private var account = ""
    @State private var typed: String?

    private var connector: ConnectorInfo? { model.data.connectors.first { $0.name == name } }

    var body: some View {
        ConnectorPage(title: connector?.label ?? name, back: { dismiss() }) {
            if let connector {
                Text(connectorFrom(connector: connector)).ui(14, .regular, look).foregroundStyle(look.palette.mute)
                    .padding(.horizontal, 4)
                if let why = model.why(name) { ConnectorProblem(text: why).padding(4) }
                if connector.auth != "none" { accounts(connector) }
                ConnectorCaption(text: "Bots")
                ConnectorCard(items: ["Choose which bots may use it"]) { title in
                    ConnectorRow(plug: false, title: title, open: { sheet = .bots }) { ConnectorChevron() }
                }
                if !connector.leaves.isEmpty {
                    ConnectorCaption(text: "What leaves your Mini")
                    Text(connector.leaves).ui(15, .regular, look).foregroundStyle(look.palette.foreground)
                        .padding(.horizontal, 4)
                }
                ConnectorCaption(text: "Tools")
                tools(connector.tools)
                remove(connector)
            }
        }
        .sheet(item: $sheet, onDismiss: { model.clearProblem() }) { which in
            Group {
                switch which {
                case .client: if let connector { ConnectorClientSheet(connector: connector, model: model) }
                case .bots: AttachConnectorSheet(connector: name, model: model)
                }
            }
            .environment(\.look, look)
        }
        .onAppear(perform: askWhichBots)
        .onChange(of: model.attachAfterConnect) { askWhichBots() }
    }

    /// After a sign-in the owner says which bots may use it.
    private func askWhichBots() {
        guard model.attachAfterConnect == name, sheet == nil else { return }
        model.attachAfterConnect = nil
        typed = nil
        sheet = .bots
    }

    @ViewBuilder private func accounts(_ connector: ConnectorInfo) -> some View {
        ConnectorCaption(text: "Accounts")
        ConnectorCard(items: shown(connector)) { account in
            let ready = account.state == "signed_in"
            ConnectorRow(
                plug: false, title: connectorAccountLabel(account: account.name),
                about: ready ? "Signed in" : ["Signed out", account.why].compactMap(\.self).joined(separator: " · ")
            ) {
                if ready {
                    ConnectorButton(label: "Sign out", of: account.name) { leaving = account }
                } else {
                    ConnectorSignInButton(
                        model: model, connector: name, label: connector.label, account: account.name)
                }
            }
        }
        .confirmationDialog(
            "Sign out of \(connector.label)?",
            isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }),
            titleVisibility: .visible, presenting: leaving
        ) { account in
            Button("Sign out", role: .destructive) {
                Task { await model.signOut(name: name, account: account.name) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { account in
            Text(connectorSignOutSays(connector: connector, account: account.name))
        }
        HStack(spacing: 10) {
            if !connector.accounts.isEmpty {
                ConnectorButton(label: "Add account") {
                    account = typed ?? ""
                    naming = true
                }
                .alert("Another \(connector.label) account", isPresented: $naming) {
                    TextField("Work", text: $account)
                    Button("Next") { typed = account.trimmingCharacters(in: .whitespacesAndNewlines) }
                    Button("Cancel", role: .cancel) {}
                }
            }
            if connector.auth == "oauth" {
                ConnectorButton(label: "Your own sign-in client") { sheet = .client }
            }
        }
        .padding(.top, 10)
    }

    /// The accounts there are, then the one the owner has just named.
    private func shown(_ connector: ConnectorInfo) -> [ConnectorAccountInfo] {
        let new = connector.accounts.isEmpty ? "default" : typed
        guard let new, !new.isEmpty, !connector.accounts.contains(where: { $0.name == new }) else {
            return connector.accounts
        }
        let one = ConnectorAccountInfo(
            name: new, state: "needs_sign_in", why: nil, scopes: [], since: 0, personas: [])
        return connector.accounts + [one]
    }

    @ViewBuilder private func tools(_ tools: ConnectorToolsInfo) -> some View {
        let kinds = [
            ("Reads by itself", tools.read), ("Asks you first", tools.write), ("Never used", tools.never),
        ].filter { !$0.1.isEmpty }
        if kinds.isEmpty {
            Text("It asks you before each tool it uses.").ui(14, .regular, look).foregroundStyle(look.palette.mute)
                .padding(.horizontal, 4)
        } else {
            ConnectorCard(items: kinds) { kind in
                VStack(alignment: .leading, spacing: 2) {
                    Text(kind.0).ui(14, .regular, look).foregroundStyle(look.palette.mute)
                    Text(kind.1.map(connectorAccountLabel).joined(separator: ", "))
                        .ui(15, .regular, look).foregroundStyle(look.palette.foreground)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 13).padding(.vertical, 10)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    private func remove(_ connector: ConnectorInfo) -> some View {
        CardButton(label: "Remove", tint: look.palette.red) { removing = true }
            .disabled(model.busy).padding(.top, 20)
            .confirmationDialog("Remove \(connector.label)?", isPresented: $removing, titleVisibility: .visible) {
                Button("Remove", role: .destructive) {
                    Task { if await model.remove(name) { dismiss() } }
                }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Its accounts are signed out, and no bot can use it any more.")
            }
    }
}
