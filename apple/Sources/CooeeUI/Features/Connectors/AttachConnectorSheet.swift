// Which bots may use one connector: opened from its page, and once after it was signed in to.
import CooeeFFI
import SwiftUI

internal struct AttachConnectorSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @State private var model: ConnectorBotsModel

    init(connector: String, model: ConnectorsModel) {
        _model = State(initialValue: ConnectorBotsModel(connector: connector, connectors: model))
    }

    var body: some View {
        ConnectorPage(title: "Which bots may use it?", back: { dismiss() }) {
            if let problem = model.problem { ConnectorProblem(text: problem) }
            if !model.bots.isEmpty {
                ConnectorCard(items: model.bots, row: row)
            }
        }
        .interactiveDismissDisabled(model.saving)
        .task { await model.load() }
    }

    private func row(_ bot: ConnectorBotsModel.Bot) -> some View {
        HStack(spacing: 12) {
            BirdView(bird: bot.persona.bird, mood: .idle, size: 34)
            VStack(alignment: .leading, spacing: 1) {
                Text(bot.persona.name).ui(16, .medium, look).foregroundStyle(look.palette.foreground)
                if let why = model.why(bot) { ConnectorProblem(text: why) }
            }
            Spacer()
            ConnectorSwitch(label: bot.persona.name, on: model.uses(bot)) { on in
                Task { await model.turn(bot, on: on) }
            }
        }
        .padding(.horizontal, 13).padding(.vertical, 10)
    }
}
