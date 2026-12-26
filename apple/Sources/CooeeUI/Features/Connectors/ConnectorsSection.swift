import CooeeFFI
import SwiftUI

/// The connectors a bot may use, in its panel.
internal struct ConnectorsSection: View {
    @Environment(\.look) private var look
    let model: BotConnectorsModel
    let bot: String
    @State private var managing: Managing?

    private struct Managing: Identifiable {
        let id: String
    }

    private var used: [BotConnector] { model.rows.filter(\.on) }

    var body: some View {
        GroupCard("Connectors", trailing: "Manage", trailingAction: { managing = Managing(id: "") }) {
            if used.isEmpty {
                Text("None yet.").ui(13, .regular, look).foregroundStyle(look.palette.mute).padding(14)
            }
            ForEach(Array(used.enumerated()), id: \.element.name) { index, item in
                if index > 0 { Hairline() }
                row(item)
            }
        }
        .sheet(item: $managing) { which in
            PersonaConnectorsView(
                model: model, bot: bot, opened: which.id.isEmpty ? nil : .init(id: which.id)
            )
            .environment(\.look, look)
        }
    }

    private func row(_ item: BotConnector) -> some View {
        ConnectorRow(
            small: true, title: item.label, about: item.about, problem: model.why(item.name),
            open: { managing = Managing(id: item.name) }
        ) {
            if let account = item.signIn {
                ConnectorSignInButton(
                    model: model.connectors, connector: item.name, label: item.label, account: account)
            } else {
                ConnectorChevron()
            }
        }
    }
}
