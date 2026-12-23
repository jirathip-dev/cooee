// Unit tests for Wave 7 `@Observable` models: PersonaPanelModel, RulesModel, SettingsModel, PairingModel,
// TerminalScreenState, TerminalKey, and TerminalModel.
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
    #expect(model.panel?.routines.count == 2)
    #expect(model.panel?.notes.count == 2)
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
    await model.addMemory("Check footnote 4 for segment splits.")
    #expect(model.panel?.notes.count == 3)
    if let first = model.panel?.notes.first { await model.deleteMemory(first) }
    #expect(model.panel?.notes.count == 2)
    await model.clearMemory()
    #expect(model.panel?.notes.isEmpty == true)

    // Library skill install & routine toggle/delete.
    if let lib = model.panel?.library.first { await model.addLibrarySkill(lib) }
    #expect(model.panel?.skills.count == 2)
    if let rt = model.panel?.routines.first {
        await model.toggleRoutine(rt)
        #expect(model.panel?.routines.first?.on == !rt.on)
        await model.deleteRoutine(rt)
        #expect(model.panel?.routines.count == 1)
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

@MainActor @Test func settingsModelManagesSignInsDevicesApprovalsPasskeysAndConnectors() async {
    let service = FixtureService()
    let settings = SettingsModel(service: service)
    await settings.loadAll()

    // Connectors badge reflects GitHub needing sign-in.
    #expect(settings.needsSignInCount == 1)
    #expect(settings.pendingApprovalsCount == 1)

    // Sign-ins: inline login start + send code flips Gemini ready.
    await settings.startLogin(provider: "gemini", account: "default", addNew: false)
    #expect(settings.activeLoginProvider == "gemini" && settings.loginScreen != nil)
    await settings.sendLoginCode("ABCD-1234")
    #expect(settings.signins.first { $0.provider == "gemini" }?.state == .ready)
    await settings.cancelLogin()
    #expect(settings.activeLoginProvider == nil)

    // Devices: approve pending `maple` ask adds device; rename & pair code work.
    if let ask = settings.pairAsks.first {
        await settings.approveAsk(ask)
        #expect(settings.pairAsks.isEmpty)
        #expect(settings.devices.contains { $0.label == "iPad Air" })
    }
    if let dev = settings.devices.first {
        await settings.renameDevice(dev, to: "Studio Desk")
        #expect(settings.devices.first?.label == "Studio Desk")
    }
    await settings.openPairCode()
    #expect(settings.pairCode?.code == "730518")

    // Connectors: add Notion from catalogue and save token -> prompts attachAfterConnect.
    await settings.addConnector("notion")
    #expect(settings.connectors.connectors.contains { $0.name == "notion" })
    if let info = await settings.startConnectorSignIn(name: "notion", account: "default") {
        let ok = await settings.submitConnectorToken(name: "notion", flow: info.flow, value: "tok-123")
        #expect(ok && settings.attachAfterConnect == "notion")
    }
    settings.stopPolling()
}

@MainActor @Test func connectorsHandleCustomURLsAuthNoneStatesAndOAuthFlowCompletion() async throws {
    let service = FixtureService()
    let settings = SettingsModel(service: service)
    await settings.loadConnectors()

    let initialSignInCount = settings.needsSignInCount
    #expect(initialSignInCount == 1)

    // Adding an MCP server URL routes to custom URL creation instead of catalogue lookup.
    await settings.addConnector("https://mcp.example.com/mcp")
    #expect(settings.problem == nil)
    let custom = try #require(settings.connectors.connectors.first { $0.host == "mcp.example.com" })
    #expect(custom.source == "typed")
    #expect(custom.reviewed == false)
    #expect(custom.auth == "none")
    #expect(!custom.requiresSignIn)
    #expect(!custom.needsSignIn)
    #expect(custom.subtitleLine == "Not reviewed · mcp.example.com")

    // auth == "none" connectors never inflate needsSignInCount.
    #expect(settings.needsSignInCount == initialSignInCount)

    // Plain non-localhost http URL surfaces validation error cleanly.
    await settings.addConnector("http://mcp.example.com/mcp")
    #expect(settings.problem != nil)

    // Local command connectors format a clean subtitle without dangling separators.
    let cmd = ConnectorInfo(
        name: "local-mcp", label: "Local MCP", publisher: "", source: "command", reviewed: false,
        host: "", leaves: "", checked: nil, auth: "none", enabled: true, accounts: [],
        tools: ConnectorToolsInfo(read: [], write: [], never: [])
    )
    #expect(cmd.subtitleLine == "Command on this Mac")
    #expect(!cmd.requiresSignIn && !cmd.needsSignIn)

    // Server origin strips paths and trailing slashes while preserving host/port.
    #expect(SettingsModel.serverOrigin(from: URL(string: "https://mac.local:4747/api/")) == "https://mac.local:4747")
    #expect(SettingsModel.serverOrigin(from: URL(string: "https://mac.local/")) == "https://mac.local")
    #expect(SettingsModel.serverOrigin(from: nil) == "https://localhost")

    // OAuth flow completion updates accounts and prompts attachAfterConnect.
    await settings.addConnector("notion")
    let info = try #require(await settings.startConnectorSignIn(name: "notion", account: "default"))
    #expect(settings.activeSignIn?.name == "notion")
    await settings.completeConnectorFlow(flow: info.flow)
    #expect(settings.activeSignIn == nil)
    #expect(settings.attachAfterConnect == "notion")
    let notion = try #require(settings.connectors.connectors.first { $0.name == "notion" })
    #expect(!notion.needsSignIn)

    // Cancel and fail clear activeSignIn cleanly.
    _ = await settings.startConnectorSignIn(name: "notion", account: "default")
    settings.cancelConnectorSignIn()
    #expect(settings.activeSignIn == nil)
    _ = await settings.startConnectorSignIn(name: "notion", account: "default")
    settings.failConnectorSignIn("Browser canceled")
    #expect(settings.activeSignIn == nil)
    #expect(settings.problem == "Browser canceled")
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

@MainActor @Test func terminalScreenAppliesUpdatesRendersCursorAndGuardsReadOnlyShells() async {
    var buf = TerminalScreenState()
    buf.apply(TerminalUpdateInfo(
        full: true, rows: 3, cols: 40, cursorRow: 1, cursorCol: 4,
        lines: [
            TerminalLineInfo(row: 0, text: "$ ls"),
            TerminalLineInfo(row: 1, text: "$ ec"),
        ]))
    #expect(buf.renderedLine(at: 0, showCursor: true) == "$ ls")
    #expect(buf.renderedLine(at: 1, showCursor: true) == "$ ec▍")
    #expect(buf.renderedLine(at: 1, showCursor: false) == "$ ec")

    // Incremental single-row update preserves row 0.
    buf.apply(TerminalUpdateInfo(
        full: false, rows: 3, cols: 40, cursorRow: 1, cursorCol: 6,
        lines: [TerminalLineInfo(row: 1, text: "$ echo")]))
    #expect(buf.lines[0] == "$ ls" && buf.renderedLine(at: 1, showCursor: true) == "$ echo▍")
    #expect(TerminalKey.escape.rawValue == "esc")
    #expect(TerminalKey.backspace.rawValue == "backspace")
    #expect(TerminalKey.enter.rawValue == "enter")
    #expect(TerminalKey.ctrl("C") == "ctrl+c")

    // TerminalModel switches between owner and read-only agent shells and starts new shells.
    let service = FixtureService()
    let term = TerminalModel(service: service)
    await term.load()
    #expect(term.shells.count == 2 && term.selected == "owner-1" && !term.isReadOnly)
    await term.select("coder · cooee")
    #expect(term.isReadOnly)
    await term.newShell()
    #expect(term.selected == "owner-3" && !term.isReadOnly)
    await term.closeShell("owner-3")
    #expect(!term.shells.contains { $0.name == "owner-3" })
}

@MainActor @Test func terminalModelLocksOn403AndUnlocksThroughUnlockTerminal() async {
    let service = FixtureService()
    service.store.with { $0.terminalLocked = true }
    let term = TerminalModel(service: service)

    await term.load()
    #expect(term.locked)
    #expect(term.shells.isEmpty)

    await term.unlock()
    #expect(!term.locked)
    #expect(term.shells.count == 2)

    // Mid-session idle lock (403 on input) transitions back to locked cleanly.
    service.store.with { $0.terminalLocked = true }
    await term.sendText("ls")
    #expect(term.locked)
}

@MainActor @Test func aSupersededTerminalWatchCannotLockOrDrawOverTheCurrentShell() async {
    let service = FixtureService()
    let term = TerminalModel(service: service)
    await term.load()
    let stale = term.watch
    await term.select("coder · cooee")
    #expect(term.watch != stale)
    let shown = term.screen

    // Late events from the replaced watch are dropped: no redraw, no lock, no detach.
    let frame = TerminalUpdateInfo(
        full: true, rows: 2, cols: 10, cursorRow: 0, cursorCol: 0,
        lines: [TerminalLineInfo(row: 0, text: "stale")])
    #expect(!term.hear(.update(frame), watch: stale))
    #expect(!term.hear(.closed(FfiError.Http(status: 401, text: "")), watch: stale))
    #expect(term.screen == shown && !term.locked && term.problem == nil)

    // The current watch's 401 still locks the terminal.
    let current = term.watch
    #expect(term.hear(.update(frame), watch: current))
    #expect(term.screen.lines.first == "stale")
    #expect(!term.hear(.closed(FfiError.Http(status: 401, text: "")), watch: current))
    #expect(term.locked)
}
