// The bots one connector can be turned on for: what "Which bots may use it?" shows and saves.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
final class ConnectorBotsModel {
    /// A bot, and what it may use.
    struct Bot: Identifiable {
        let persona: PersonaDetail
        let connectors: BotConnectorsModel
        var id: String { persona.id }
    }

    let connector: String
    private(set) var bots: [Bot] = []
    /// Why the bots could not be read.
    private(set) var problem: String?

    @ObservationIgnored private let connectors: ConnectorsModel

    init(connector: String, connectors: ConnectorsModel) {
        self.connector = connector
        self.connectors = connectors
    }

    var saving: Bool { bots.contains { $0.connectors.saving } }

    func load() async {
        guard let service = connectors.service else { return }
        do {
            let asked = connectors.store.ask()
            bots = try await service.personas().map { persona in
                let one = BotConnectorsModel(personaId: persona.id, connectors: connectors)
                one.show(persona.mcp, asked: asked)
                return Bot(persona: persona, connectors: one)
            }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    func uses(_ bot: Bot) -> Bool { bot.connectors.picks.contains { $0.server == connector } }

    /// Why turning this connector on or off for `bot` failed.
    func why(_ bot: Bot) -> String? {
        bot.connectors.problem.flatMap { $0.connector == connector ? $0.why : nil }
    }

    func turn(_ bot: Bot, on: Bool) async { await bot.connectors.change(.use(connector: connector, on: on)) }
}
