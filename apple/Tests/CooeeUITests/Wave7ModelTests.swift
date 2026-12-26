// Unit tests for Wave 7 `@Observable` models: PersonaPanelModel, RulesModel, SettingsModel, and PairingModel.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

@MainActor @Test func personaPanelLoadsEditsMemorySkillsRoutinesAndConnectors() async {
    let service = FixtureService()
    let model = PersonaPanelModel(personaId: "analyst", threadId: "t-analyst", service: service)
    await model.load()
    #expect(model.panel?.persona.name == "Analyst")
    #expect(model.modelLabel == "GPT-5.5")
    #expect(model.routines.rows.count == 2)
    #expect(model.memory.notes.count == 2)
    #expect(model.panel?.skills.count == 1 && model.panel?.library.count == 2)

    // Edit persona name and save.
    model.beginEdit()
    model.draft?.name = "Senior Analyst"
    let saved = await model.saveDraft()
    #expect(saved?.name == "Senior Analyst" && model.panel?.persona.name == "Senior Analyst")

    // Switch agent & model.
    #expect(await model.pickAgent(agent: "claude", account: "work", model: "claude-opus-5-5"))
    #expect(model.modelLabel == "Opus 5.5")

    // Memory add, delete, clear.
    await model.memory.add("Check footnote 4 for segment splits.")
    #expect(model.memory.notes.count == 3)
    if let first = model.memory.notes.first { await model.memory.delete(first) }
    #expect(model.memory.notes.count == 2)
    await model.memory.clear()
    #expect(model.memory.notes.isEmpty)

    // Library skill install & routine toggle/delete.
    model.skills.teach(thread: model.threadId, bot: "Analyst")
    if let teacher = model.skills.teaching, let lib = teacher.library.first { await teacher.add(lib) }
    #expect(model.panel?.skills.count == 2)
    if let rt = model.routines.rows.first {
        await model.routines.toggle(rt)
        #expect(model.routines.rows.first?.on == !rt.on)
        await model.routines.edit(rt, bot: "Analyst")
        await model.routines.open?.delete()
        #expect(model.routines.rows.count == 1)
    }

    // Attach connectors.
    await model.setConnectors([ConnectorPick(server: "github", account: "personal")])
    #expect(model.panel?.persona.mcp == [ConnectorPick(server: "github", account: "personal")])
}

@MainActor @Test func chiefCannotBeDeleted() async {
    let service = FixtureService()
    let model = PersonaPanelModel(personaId: "chief", service: service)
    await model.load()
    #expect(await model.deletePersona() == false)
}

@MainActor @Test func rulesOrderStrictestFirstFlagAgentGapsAndValidateAdd() async {
    let service = FixtureService()
    let codex = Fixtures.sampleAgents().first { $0.id == "codex" }
    let model = RulesModel(personaId: "analyst", personaName: "Analyst", agent: codex, service: service)
    await model.load()
    #expect(model.rules.map(\.effect) == [.deny, .ask, .allow, .allow])

    // Codex has a fetch gap -> fetch rule gets amber gap note; run rule does not.
    let fetchRule = model.rules.first { $0.kind == .fetch }
    let runRule = model.rules.first { $0.kind == .run }
    #expect(fetchRule.flatMap { model.gapNote(for: $0) } == "Codex never asks for this")
    #expect(runRule.flatMap { model.gapNote(for: $0) } == nil)

    // Empty pattern surfaces server 400 error inline.
    #expect(await model.add(effect: .deny, kind: .run, pattern: "   ", folder: nil) == false)
    #expect(model.addError != nil)

    // Adding a deny rule places it at the top (strictest first).
    #expect(await model.add(effect: .deny, kind: .run, pattern: "rm -rf *", folder: nil) == true)
    #expect(model.rules.first?.pattern == "rm -rf *" && model.rules.first?.effect == .deny)

    // Folder-scoped rules accept host `~` paths and reject relative paths.
    #expect(await model.add(effect: .allow, kind: .read, pattern: "*.md", folder: "~/workspace/project") == true)
    #expect(model.rules.contains { $0.pattern == "*.md" && $0.folder == "~/workspace/project" })
    #expect(await model.add(effect: .allow, kind: .read, pattern: "*.txt", folder: "relative/path") == false)
    #expect(model.addError != nil)

    // Remove rule and update Anything else mode.
    if let added = model.rules.first { await model.remove(added) }
    #expect(!model.rules.contains { $0.pattern == "rm -rf *" })
    await model.setAsksMode(.all)
    #expect(model.asksMode == .all)
}

@MainActor @Test func settingsModelManagesSignInsDevicesApprovalsPasskeysAndConnectors() async throws {
    let service = FixtureService()
    let settings = SettingsModel(service: service)
    await settings.loadAll()

    // Connectors badge reflects GitHub needing sign-in.
    #expect(settings.connectors.needsSignInCount == 1)
    #expect(settings.devices.pairAsks.count == 1)

    // Sign-ins: a pasted code signs the account in.
    await settings.signIns.signOut(settings.signIns.rows[2])
    #expect(settings.signIns.rows[2].state == .signedOut)
    await settings.signIns.start(provider: "gemini", account: "work")
    while settings.signIns.card?.canAnswer != true { await Task.yield() }
    settings.signIns.answer = "ABCD-1234"
    await settings.signIns.send()
    #expect(try await service.signins()[2].state == .ready)
    await settings.signIns.cancel()
    #expect(settings.signIns.card == nil)

    // Devices: approve pending `maple` ask adds device; rename & pair code work.
    if let ask = settings.devices.pairAsks.first {
        await settings.devices.approveAsk(ask)
        #expect(settings.devices.pairAsks.isEmpty)
        #expect(settings.devices.rows.contains { $0.label == "iPad Air" })
    }
    if let dev = settings.devices.rows.first {
        await settings.devices.renameDevice(dev, to: "Studio Desk")
        #expect(settings.devices.rows.first?.label == "Studio Desk")
    }
    await settings.devices.openPairCode()
    #expect(settings.devices.pairCode?.code == "730518")

    // Connectors: add Notion from catalogue and save token -> prompts attachAfterConnect.
    await settings.connectors.add("notion")
    #expect(settings.connectors.data.connectors.contains { $0.name == "notion" })
    if let info = await settings.connectors.startSignIn(name: "notion", account: "default") {
        let ok = await settings.connectors.submitToken(name: "notion", flow: info.flow, value: "tok-123")
        #expect(ok && settings.connectors.attachAfterConnect == "notion")
    }
    settings.stopPolling()
}

@MainActor @Test func aFailureShowsOnlyInTheSettingsSectionItHappenedIn() async {
    let settings = SettingsModel(service: FixtureService())
    await settings.loadAll()
    #expect(settings.needsAttention)
    await settings.connectors.add("http://mcp.example.com/mcp")
    #expect(settings.connectors.problem != nil)
    #expect(settings.signIns.problem == nil)
    #expect(settings.devices.problem == nil)
}

@MainActor @Test func notificationsFollowTheServerTheAppIsPairedWith() async {
    let app = AppModel(service: FixtureService())
    #expect(app.push.service != nil)
    app.unpair()
    #expect(app.push.service == nil)
}

@MainActor @Test func connectorsHandleCustomURLsAuthNoneStatesAndOAuthFlowCompletion() async throws {
    let service = FixtureService()
    let settings = SettingsModel(service: service)
    await settings.connectors.load()

    let initialSignInCount = settings.connectors.needsSignInCount
    #expect(initialSignInCount == 1)

    // Adding an MCP server URL routes to custom URL creation instead of catalogue lookup.
    await settings.connectors.add("https://mcp.example.com/mcp")
    #expect(settings.connectors.problem == nil)
    let custom = try #require(settings.connectors.data.connectors.first { $0.host == "mcp.example.com" })
    #expect(custom.source == "typed")
    #expect(custom.reviewed == false)
    #expect(custom.auth == "none")
    #expect(!custom.requiresSignIn)
    #expect(!custom.needsSignIn)
    #expect(custom.subtitleLine == "Not reviewed · mcp.example.com")

    // auth == "none" connectors never inflate needsSignInCount.
    #expect(settings.connectors.needsSignInCount == initialSignInCount)

    // Plain non-localhost http URL surfaces validation error cleanly.
    await settings.connectors.add("http://mcp.example.com/mcp")
    #expect(settings.connectors.problem != nil)

    // Local command connectors format a clean subtitle without dangling separators.
    let cmd = ConnectorInfo(
        name: "local-mcp", label: "Local MCP", publisher: "", source: "command", reviewed: false,
        host: "", leaves: "", checked: nil, auth: "none", enabled: true, accounts: [],
        tools: ConnectorToolsInfo(read: [], write: [], never: [])
    )
    #expect(cmd.subtitleLine == "Command on this Mac")
    #expect(!cmd.requiresSignIn && !cmd.needsSignIn)

    // Server origin strips paths and trailing slashes while preserving host/port.
    #expect(ConnectorsModel.serverOrigin(from: URL(string: "https://mac.local:4747/api/")) == "https://mac.local:4747")
    #expect(ConnectorsModel.serverOrigin(from: URL(string: "https://mac.local/")) == "https://mac.local")
    #expect(ConnectorsModel.serverOrigin(from: nil) == "https://localhost")

    // OAuth flow completion updates accounts and prompts attachAfterConnect.
    await settings.connectors.add("notion")
    let info = try #require(await settings.connectors.startSignIn(name: "notion", account: "default"))
    #expect(settings.connectors.activeSignIn?.name == "notion")
    await settings.connectors.completeSignIn(flow: info.flow)
    #expect(settings.connectors.activeSignIn == nil)
    #expect(settings.connectors.attachAfterConnect == "notion")
    let notion = try #require(settings.connectors.data.connectors.first { $0.name == "notion" })
    #expect(!notion.needsSignIn)

    // Cancel and fail clear activeSignIn cleanly.
    _ = await settings.connectors.startSignIn(name: "notion", account: "default")
    settings.connectors.cancelSignIn()
    #expect(settings.connectors.activeSignIn == nil)
    _ = await settings.connectors.startSignIn(name: "notion", account: "default")
    settings.connectors.failSignIn("Browser canceled")
    #expect(settings.connectors.activeSignIn == nil)
    #expect(settings.connectors.problem == "Browser canceled")
}

private final class StubPairingTransport: PairingTransport, @unchecked Sendable {
    var pairAnswer: PairResult = .paired(token: "tok-pair")
    var claimSequence: [ClaimResult] = [.paired(token: "tok-claim")]
    var cancelled: [String] = []
    private let lock = NSLock()

    func pair(url: String, code: String, device: String) async throws -> PairResult { pairAnswer }

    func pairRequest(url: String, device: String) async throws -> PairAsked {
        PairAsked(word: "maple", claim: "cl-1")
    }

    func pairClaim(url: String, claim: String, device: String) async throws -> ClaimResult {
        lock.withLock {
            claimSequence.count > 1 ? claimSequence.removeFirst() : (claimSequence.first ?? .gone)
        }
    }

    func pairCancel(url: String, claim: String, device: String) async throws {
        lock.withLock { cancelled.append(claim) }
    }
}

@MainActor @Test func pairingModelParsesQRLinksHandlesErrorsAndApprovesCheckWord() async {
    let transport = StubPairingTransport()
    var paired: (String, String)?
    let model = PairingModel(device: "iPhone", transport: transport) { url, token in paired = (url, token) }

    // QR link with code pairs immediately.
    await model.handleScanned("https://mac-studio.local:4747/pair?code=730518")
    #expect(paired?.0 == "https://mac-studio.local:4747" && paired?.1 == "tok-pair")
    #expect(model.step == .paired(url: "https://mac-studio.local:4747", token: "tok-pair"))

    // Wrong code surfaces tries left.
    transport.pairAnswer = .wrong(left: 2)
    await model.submitCode(url: "mac.local:4747", code: "111111")
    #expect(model.problem?.contains("2 tries left") == true)

    // Check-word request enters waiting state and cancel invokes transport.
    transport.claimSequence = [.waiting]
    await model.requestApproval(url: "https://mac.local:4747")
    if case .waiting(_, let word, _) = model.step {
        #expect(word == "maple")
    } else {
        Issue.record("expected waiting step, got \(model.step)")
    }
    await model.cancelWaiting()
    #expect(transport.cancelled == ["cl-1"])
}
