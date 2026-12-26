// Which connectors, accounts and tools one bot may use. The bot panel holds it and fills it when the panel loads.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class BotConnectorsModel {
    public let connectors: ConnectorsModel

    @ObservationIgnored private let bot: BotPicks
    @ObservationIgnored private let personaId: String
    /// Takes the bot as the server saved it.
    @ObservationIgnored var changed: (PersonaDetail) -> Void = { _ in }

    public init(personaId: String, connectors: ConnectorsModel) {
        self.personaId = personaId
        self.connectors = connectors
        bot = connectors.store.bot(personaId)
    }

    public var picks: [ConnectorPick] { bot.now }
    public var problem: (connector: String, why: String)? { bot.problem }
    public var saving: Bool { bot.saving }
    public var rows: [BotConnector] { botConnectors(connectors: connectors.data.connectors, picks: picks) }

    /// Why the last change to `connector`, or its sign-in, failed.
    public func why(_ connector: String) -> String? {
        problem?.connector == connector ? problem?.why : connectors.why(connector)
    }

    func show(_ picks: [ConnectorPick], asked: Int) { bot.show(picks, asked: asked) }

    /// Shows the change at once and saves it. One save runs at a time, and the last choice wins.
    public func change(_ change: PickChange) async {
        guard let service = connectors.service else { return }
        bot.choose(change, of: connectors.data.connectors)
        guard !bot.saving else { return }
        bot.saving = true
        defer { bot.saving = false }
        while bot.now != bot.saved {
            let sent = bot.now
            do {
                let answer = try await service.setPersonaConnectors(personaId: personaId, picks: sent)
                connectors.store.saved(answer.mcp, of: bot)
                bot.settle(after: sent)
                changed(answer)
            } catch {
                bot.refused(error.localizedDescription)
            }
        }
    }
}
