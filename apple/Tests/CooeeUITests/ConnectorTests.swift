// Connectors on the iPhone: adding, signing in, cancelling, and what one bot may use.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

/// A server whose answers a test can change.
@MainActor private final class Server {
    let service = FixtureService()
    let model: ConnectorsModel

    init() async {
        model = ConnectorsModel(service: service, pause: .zero)
        await model.load()
    }

    func set(flow: [FlowAnswer]) { service.store.with { $0.flowAnswers = flow } }
    func refuse(_ why: String?) { service.store.with { $0.connectorRefusal = why } }
    var asked: Int { service.store.with { $0.flowsAsked } }

    /// Waits until the sign-in is over.
    func over() async { await model.poll?.value }
}

private func waiting() -> FlowAnswer { .success(ConnectorFlowInfo(state: "waiting", connector: "notion", account: "default", why: nil)) }

@MainActor @Test func aSignInInTheBrowserComesBackByItself() async throws {
    let server = await Server()
    #expect(await server.model.add("notion") == "notion")
    #expect(server.model.needsSignInCount == 2)
    server.set(flow: [waiting(), .failure(.Network(why: "gone", offline: true)), waiting()])
    let info = try #require(await server.model.startSignIn(name: "notion", account: "default"))
    #expect(info.open != nil && server.model.activeSignIn?.info?.flow == info.flow)
    await server.over()
    #expect(server.model.attachAfterConnect == "notion" && server.model.problem == nil)
    #expect(server.model.needsSignInCount == 1)
}

@MainActor @Test func cancelStopsTheWaiting() async throws {
    let server = await Server()
    await server.model.add("notion")
    server.set(flow: Array(repeating: waiting(), count: 5000))
    _ = try #require(await server.model.startSignIn(name: "notion", account: "default"))
    let poll = try #require(server.model.poll)
    while server.asked < 2 { await Task.yield() }
    server.model.cancelSignIn()
    await poll.value
    #expect(server.asked < 5000 && server.model.poll == nil)
    #expect(server.model.activeSignIn == nil && server.model.attachAfterConnect == nil && server.model.problem == nil)
}

@MainActor @Test func aSignInThatFailsSaysWhyAtItsConnector() async throws {
    let server = await Server()
    await server.model.add("notion")
    server.set(flow: [
        .success(ConnectorFlowInfo(state: "failed", connector: "notion", account: "default", why: "You said no."))
    ])
    _ = await server.model.startSignIn(name: "notion", account: "default")
    await server.over()
    #expect(server.model.why("notion") == "You said no." && server.model.why("linear") == nil)
    server.set(flow: [.failure(.Http(status: 404, text: "no such sign-in"))])
    _ = await server.model.startSignIn(name: "notion", account: "default")
    #expect(server.model.why("notion") == nil)
    await server.over()
    #expect(server.model.why("notion") == "no such sign-in" && server.model.attachAfterConnect == nil)
}

@MainActor @Test func aRefusedTokenCanBeTriedAgain() async throws {
    let server = await Server()
    let info = try #require(await server.model.startSignIn(name: "github", account: "personal"))
    #expect(info.open == nil && info.help != nil)
    server.refuse("GitHub did not take it")
    #expect(await !server.model.submitToken("bad"))
    #expect(server.model.why("github") == "GitHub did not take it" && server.model.activeSignIn != nil)
    server.refuse(nil)
    #expect(await server.model.submitToken("good"))
    #expect(server.model.activeSignIn == nil && server.model.attachAfterConnect == "github")
    #expect(server.model.needsSignInCount == 0)
}

@MainActor @Test func aRefusedAddressIsNotAddedAndSaysWhy() async {
    let server = await Server()
    #expect(await server.model.add("http://mcp.example.com/mcp") == nil)
    #expect(server.model.why("") != nil)
    #expect(await server.model.add(" https://mcp.example.com/mcp ") == "mcp-example-com")
    #expect(server.model.problem == nil && server.model.needsSignInCount == 1)
    #expect(await server.model.remove("mcp-example-com"))
    #expect(!server.model.data.connectors.contains { $0.name == "mcp-example-com" })
}

@MainActor private func analyst() async -> PersonaPanelModel {
    let model = PersonaPanelModel(personaId: "analyst", threadId: "t-analyst", service: FixtureService())
    await model.load()
    return model
}

@MainActor @Test func aBotGetsAConnectorAnAccountAndTools() async throws {
    let panel = await analyst()
    let bot = panel.connectors
    let linear = try #require(bot.rows.first { $0.name == "linear" })
    #expect(linear.on && linear.about == "Work · asks before changes")
    #expect(bot.rows.first { $0.name == "github" }?.signIn == "personal")
    await bot.change(.tool(connector: "linear", tool: "create_issue", on: false))
    #expect(panel.panel?.persona.mcp.first?.tools?.contains("create_issue") == false)
    await bot.change(.use(connector: "linear", on: false))
    #expect(panel.panel?.persona.mcp.isEmpty == true)
    await bot.change(.use(connector: "linear", on: true))
    #expect(panel.panel?.persona.mcp.first?.account == "work")
    #expect(panel.panel?.persona.mcp.first?.tools?.contains("create_issue") == false)
}

@MainActor @Test func quickChoicesAreSavedInOrderAndTheLastOneWins() async {
    let panel = await analyst()
    let bot = panel.connectors
    // One task for each tap, as the screens do: they start in order, which `async let` does not promise.
    let taps = [false, true, false].map { on in Task { await bot.change(.use(connector: "linear", on: on)) } }
    for tap in taps { await tap.value }
    #expect(bot.picks.isEmpty && panel.panel?.persona.mcp.isEmpty == true)
}

@MainActor @Test func aRefusedChoiceGoesBackAndSaysWhy() async throws {
    let service = FixtureService()
    let panel = PersonaPanelModel(personaId: "analyst", threadId: "t-analyst", service: service)
    await panel.load()
    service.store.with { $0.connectorRefusal = "No room for it" }
    await panel.connectors.change(.use(connector: "linear", on: false))
    #expect(panel.connectors.why("linear") == "No room for it" && panel.connectors.why("github") == nil)
    #expect(panel.connectors.rows.first { $0.name == "linear" }?.on == true)
}

@MainActor @Test func aRefusedLaterChoiceSaysWhyAtItsOwnConnector() async throws {
    let service = FixtureService()
    let panel = PersonaPanelModel(personaId: "analyst", threadId: "t-analyst", service: service)
    await panel.load()
    let bot = panel.connectors
    let shown = bot.changed
    bot.changed = { saved in
        shown(saved)
        service.store.with { $0.connectorRefusal = "No room for it" }
    }
    let changes: [PickChange] = [
        .tool(connector: "linear", tool: "create_issue", on: false), .use(connector: "github", on: true),
    ]
    let taps = changes.map { change in Task { await bot.change(change) } }
    for tap in taps { await tap.value }
    #expect(bot.why("github") == "No room for it" && bot.why("linear") == nil)
    #expect(bot.picks.map(\.server) == ["linear"] && bot.picks.first?.tools?.contains("create_issue") == false)
}

/// The fixture's analyst, limited to reading Linear's issues as `work`.
@MainActor private func limited(_ service: FixtureService) -> ConnectorPick {
    let pick = ConnectorPick(server: "linear", account: "work", tools: ["list_issues"])
    service.store.with { s in
        for i in s.personas.indices where s.personas[i].id == "analyst" { s.personas[i].mcp = [pick] }
    }
    return pick
}

@MainActor private func saved(_ service: FixtureService) -> [ConnectorPick]? {
    service.store.with { s in s.personas.first { $0.id == "analyst" }?.mcp }
}

/// Opens "Which bots may use it?" for Linear, as a fresh sheet does, and turns it for the analyst.
@MainActor private func turnInSheet(_ connectors: ConnectorsModel, _ turns: Bool...) async throws -> ConnectorBotsModel {
    let sheet = ConnectorBotsModel(connector: "linear", connectors: connectors)
    await sheet.load()
    let bot = try #require(sheet.bots.first { $0.id == "analyst" })
    let taps = turns.map { on in Task { await sheet.turn(bot, on: on) } }
    for tap in taps { await tap.value }
    #expect(sheet.uses(bot) == turns.last)
    return sheet
}

@MainActor @Test func aBotTurnedOffAndOnInTheSheetKeepsItsAccountAndTools() async throws {
    let service = FixtureService()
    let settings = ConnectorsModel(service: service)
    await settings.load()
    let pick = limited(service)
    let sheet = try await turnInSheet(settings, false)
    #expect(saved(service) == [])
    await sheet.turn(try #require(sheet.bots.first { $0.id == "analyst" }), on: true)
    #expect(saved(service) == [pick])
    _ = try await turnInSheet(settings, false)
    _ = try await turnInSheet(settings, true)
    #expect(saved(service) == [pick], "also after the sheet was closed")
    _ = try await turnInSheet(settings, false, true)
    #expect(saved(service) == [pick], "also when tapped quickly")
}

@MainActor @Test func aConnectorTurnedOffInThePanelKeepsItsLimitInSettings() async throws {
    let service = FixtureService()
    let settings = ConnectorsModel(service: service)
    await settings.load()
    let pick = limited(service)
    let panel = PersonaPanelModel(personaId: "analyst", service: service, connectors: settings.store)
    await panel.load()
    await panel.connectors.change(.use(connector: "linear", on: false))
    _ = try await turnInSheet(settings, true)
    #expect(saved(service) == [pick])
    _ = try await turnInSheet(settings, false)
    #expect(await settings.remove("linear"))
    #expect(settings.store.bot("analyst").had.isEmpty, "a removed connector starts afresh")
}

@MainActor @Test func aRefusedTurnInTheSheetSaysWhyAtItsBot() async throws {
    let service = FixtureService()
    let settings = ConnectorsModel(service: service)
    await settings.load()
    let sheet = ConnectorBotsModel(connector: "linear", connectors: settings)
    await sheet.load()
    service.store.with { $0.connectorRefusal = "No room for it" }
    let bot = try #require(sheet.bots.first { $0.id == "analyst" })
    await sheet.turn(bot, on: false)
    #expect(sheet.uses(bot) && !sheet.saving)
    #expect(sheet.bots.filter { sheet.why($0) != nil }.map(\.id) == ["analyst"])
}

/// The app with the analyst's panel loaded, as on a wide iPad, where it stays open behind Settings.
@MainActor private func panelBehindSettings(
    _ service: FixtureService
) async -> (settings: ConnectorsModel, panel: PersonaPanelModel) {
    let app = AppModel(service: service)
    let panel = app.panelModel(for: "analyst", threadId: "t-analyst")
    await panel.load()
    await app.settings.connectors.load()
    return (app.settings.connectors, panel)
}

@MainActor @Test func anOpenPanelDoesNotGiveBackWhatSettingsTurnedOff() async throws {
    let service = FixtureService()
    let (settings, panel) = await panelBehindSettings(service)
    let sheet = try await turnInSheet(settings, false)
    #expect(panel.connectors.rows.first { $0.name == "linear" }?.on == false)
    await panel.connectors.change(.use(connector: "github", on: true))
    #expect(saved(service)?.map(\.server) == ["github"])
    await sheet.turn(try #require(sheet.bots.first { $0.id == "analyst" }), on: true)
    #expect(saved(service)?.map(\.server) == ["github", "linear"], "nor does Settings undo the panel")
}

@MainActor @Test func anOpenPanelForgetsAConnectorRemovedInSettings() async {
    let service = FixtureService()
    let (settings, panel) = await panelBehindSettings(service)
    #expect(await settings.remove("linear"))
    #expect(panel.connectors.rows.map(\.name) == ["github"])
    await panel.connectors.change(.use(connector: "github", on: true))
    #expect(panel.connectors.problem == nil && saved(service)?.map(\.server) == ["github"])
}

/// Makes `call`, but its answer arrives only after `during`, which starts once the server has read it. `hook` sets what the
/// server does in between.
@MainActor func answerLate(
    _ call: @escaping @MainActor () async -> Void, hook: ((@Sendable () async -> Void)?) -> Void,
    during: () async throws -> Void
) async rethrows {
    let (read, arrive) = (AsyncStream.makeStream(of: Void.self), AsyncStream.makeStream(of: Void.self))
    hook {
        read.continuation.finish()
        for await _ in arrive.stream {}
    }
    let asked = Task { await call() }
    for await _ in read.stream {}
    hook(nil)
    defer { arrive.continuation.finish() }
    try await during()
    arrive.continuation.finish()
    await asked.value
}

/// Loads `panel` again, and does `during` while the answer is on its way.
@MainActor private func loadLate(
    _ panel: PersonaPanelModel, _ service: FixtureService, during: () async throws -> Void
) async rethrows {
    try await answerLate(
        { await panel.load() }, hook: { hook in service.store.with { $0.panelOnItsWay = hook } }, during: during)
}

@MainActor @Test func aLatePanelAnswerDoesNotGiveBackWhatWasTurnedOff() async {
    let service = FixtureService()
    let (_, panel) = await panelBehindSettings(service)
    await loadLate(panel, service) { await panel.connectors.change(.use(connector: "linear", on: false)) }
    #expect(panel.connectors.picks.isEmpty)
    await panel.connectors.change(.use(connector: "github", on: true))
    #expect(saved(service)?.map(\.server) == ["github"])
    service.store.with { s in
        for i in s.personas.indices where s.personas[i].id == "analyst" { s.personas[i].mcp = [] }
    }
    await panel.load()
    #expect(panel.connectors.picks.isEmpty, "an answer asked for after the save counts")
}

@MainActor @Test func aLatePanelAnswerDoesNotUndoSettings() async throws {
    let service = FixtureService()
    let (settings, panel) = await panelBehindSettings(service)
    try await loadLate(panel, service) { _ = try await turnInSheet(settings, false) }
    #expect(panel.connectors.picks.isEmpty)
    _ = try await turnInSheet(settings, true)
    await loadLate(panel, service) { _ = await settings.remove("linear") }
    #expect(panel.connectors.picks.isEmpty && panel.connectors.rows.map(\.name) == ["github"])
}
