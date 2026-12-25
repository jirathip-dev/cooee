import CooeeFFI
import SwiftUI

/// The connectors a bot may use, in its panel.
internal struct ConnectorsSection: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel
    let persona: PersonaDetail
    @State private var managing = false

    var body: some View {
        GroupCard("Connectors", trailing: "Manage", trailingAction: { managing = true }) {
            Button { managing = true } label: {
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
        .sheet(isPresented: $managing) {
            PersonaConnectorsView(model: model).environment(\.look, look)
        }
    }
}
