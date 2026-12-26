// "Manage" in the bot panel (`docs/design`, "Connectors"): the services this bot may use, each with a switch, or a
// Sign in button when it is signed out. A row opens its accounts and tools.
import CooeeFFI
import SwiftUI

internal struct PersonaConnectorsView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let model: BotConnectorsModel
    let bot: String
    @State var opened: Opened?
    @State private var adding = false

    struct Opened: Identifiable {
        let id: String
    }

    var body: some View {
        ConnectorPage(title: "Connectors", back: { dismiss() }, add: { adding = true }) {
            if model.rows.isEmpty {
                Text("No connectors yet. Add one with +.").ui(14, .regular, look).foregroundStyle(look.palette.mute)
            } else {
                ConnectorCard(items: model.rows, row: row)
            }
            if !adding, let why = model.connectors.listProblem { ConnectorProblem(text: why).padding(.top, 10) }
        }
        .interactiveDismissDisabled(model.saving)
        .sheet(isPresented: $adding) { AddConnectorSheet(model: model.connectors).environment(\.look, look) }
        .sheet(item: $opened) {
            BotConnectorView(model: model, bot: bot, name: $0.id).environment(\.look, look)
        }
    }

    private func row(_ item: BotConnector) -> some View {
        ConnectorRow(
            title: item.label, about: item.about, problem: model.why(item.name),
            open: { opened = Opened(id: item.name) }
        ) {
            BotConnectorAct(model: model, item: item)
        }
    }
}

/// The end of a bot's connector row: a switch, or Sign in.
struct BotConnectorAct: View {
    let model: BotConnectorsModel
    let item: BotConnector

    var body: some View {
        if let account = item.signIn {
            ConnectorSignInButton(
                model: model.connectors, connector: item.name, label: item.label, account: account)
        } else {
            ConnectorSwitch(label: item.label, on: item.on) { on in
                Task { await model.change(.use(connector: item.name, on: on)) }
            }
        }
    }
}

/// One connector for one bot: whether it may use it, as which account, and with which tools.
struct BotConnectorView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let model: BotConnectorsModel
    let bot: String
    let name: String

    var body: some View {
        let item = model.rows.first { $0.name == name }
        ConnectorPage(title: item?.label ?? name, back: { dismiss() }) {
            if let item {
                ConnectorCard(items: [item]) { item in
                    ConnectorRow(title: "\(bot) may use it", about: item.about, problem: model.why(name)) {
                        ConnectorSwitch(label: item.label, on: item.on) { on in
                            Task { await model.change(.use(connector: name, on: on)) }
                        }
                    }
                }
                if !item.accounts.isEmpty, item.on || item.signIn != nil {
                    ConnectorCaption(text: "Account")
                    ConnectorCard(items: item.accounts) { account(item, $0) }
                } else if let account = item.signIn {
                    ConnectorSignInButton(
                        model: model.connectors, connector: name, label: item.label, account: account
                    )
                    .padding(.top, 14)
                }
                if item.on {
                    ConnectorCaption(text: "Tools")
                    tools(item)
                }
            }
        }
        .interactiveDismissDisabled(model.saving)
    }

    private func account(_ item: BotConnector, _ account: BotAccount) -> some View {
        ConnectorRow(
            plug: false, title: account.label, about: account.signedIn ? "" : "Signed out",
            open: account.signedIn && item.on
                ? { Task { await model.change(.account(connector: name, account: account.name)) } } : nil
        ) {
            if !account.signedIn {
                ConnectorSignInButton(
                    model: model.connectors, connector: name, label: item.label, account: account.name)
            } else if account.on {
                Image(systemName: "checkmark").font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(look.palette.foreground).accessibilityLabel("Used")
            }
        }
    }

    @ViewBuilder private func tools(_ item: BotConnector) -> some View {
        if item.tools.isEmpty {
            Text("Every tool it offers. It asks you before each use.")
                .ui(14, .regular, look).foregroundStyle(look.palette.mute).padding(.horizontal, 4)
        } else {
            ConnectorCard(items: item.tools) { tool in
                ConnectorRow(plug: false, title: tool.label, about: tool.about) {
                    ConnectorSwitch(label: tool.label, on: tool.on) { on in
                        Task { await model.change(.tool(connector: name, tool: tool.name, on: on)) }
                    }
                }
            }
        }
    }
}
