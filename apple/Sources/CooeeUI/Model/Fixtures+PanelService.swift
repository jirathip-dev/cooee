// `PanelService` conformance for `FixtureService` (Persona Panel, Rules, Settings, Connectors, Terminal).
import CooeeFFI
import Foundation

extension FixtureService: PanelService {
    public func personas() async throws -> [PersonaDetail] { store.with { $0.personas } }

    public func persona(id: String) async throws -> PersonaDetail {
        store.with { s in s.personas.first { $0.id == id } ?? s.personas[0] }
    }

    public func savePersona(draft: PersonaDetail) async throws -> PersonaDetail {
        store.with { s in
            var saved = draft
            if saved.id.isEmpty { saved.id = "p-\(s.personas.count + 1)" }
            if let idx = s.personas.firstIndex(where: { $0.id == saved.id }) { s.personas[idx] = saved } else { s.personas.append(saved) }
            return saved
        }
    }

    public func deletePersona(id: String) async throws { store.with { $0.personas.removeAll { $0.id == id } } }

    public func personaPanel(id: String) async throws -> PersonaPanelData {
        store.with { s in
            let p = s.personas.first { $0.id == id } ?? s.personas[0]
            return PersonaPanelData(
                persona: p, routines: s.routines[p.id] ?? [], notes: s.notes[p.id] ?? [],
                skills: s.skills[p.id] ?? [],
                library: s.library.filter { lib in !(s.skills[p.id] ?? []).contains { $0.name == lib.name } },
                teach: [
                    TeachAction(label: "Teach a skill", action: "skill"),
                    TeachAction(label: "Set up a routine", action: "routine"),
                ])
        }
    }

    public func agents() async throws -> [AgentOption] { Fixtures.sampleAgents() }
    public func models() async throws -> [ModelOffer] { Fixtures.sampleModels() }

    public func addMemory(personaId: String, text: String) async throws -> MemoryNote? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        return store.with { s in
            let note = MemoryNote(id: UUID().uuidString, text: trimmed, by: "owner", at: Fixtures.ago(0))
            s.notes[personaId, default: []].insert(note, at: 0)
            return note
        }
    }

    public func deleteMemory(personaId: String, noteId: String) async throws {
        store.with { $0.notes[personaId]?.removeAll { $0.id == noteId } }
    }

    public func clearMemory(personaId: String) async throws { store.with { $0.notes[personaId] = [] } }

    public func setPersonaConnectors(personaId: String, picks: [ConnectorPick]) async throws -> PersonaDetail {
        store.with { s in
            if let idx = s.personas.firstIndex(where: { $0.id == personaId }) {
                s.personas[idx].mcp = picks
                return s.personas[idx]
            }
            return s.personas[0]
        }
    }

    public func addLibrarySkill(personaId: String, name: String) async throws -> PersonaPanelData {
        store.with { s in
            if let found = s.library.first(where: { $0.name == name }) { s.skills[personaId, default: []].append(found) }
        }
        return try await personaPanel(id: personaId)
    }

    public func teachPersona(personaId: String, thread: String, action: String) async throws {}

    public func setRoutinePaused(id: String, paused: Bool) async throws {
        store.with { s in
            for key in s.routines.keys {
                if let idx = s.routines[key]?.firstIndex(where: { $0.id == id }) { s.routines[key]?[idx].on = !paused }
            }
        }
    }

    public func deleteRoutine(id: String) async throws {
        store.with { s in for key in s.routines.keys { s.routines[key]?.removeAll { $0.id == id } } }
    }

    public func rules(personaId: String) async throws -> [RuleItem] {
        store.with { s in
            if let existing = s.rules[personaId] { return existing }
            let seeded = Fixtures.sampleRules(for: personaId)
            s.rules[personaId] = seeded
            return seeded
        }
    }

    public func addRule(personaId: String, rule: NewRuleInput) async throws -> RuleItem {
        let pattern = rule.pattern.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !pattern.isEmpty else { throw FfiError.Http(status: 400, text: "Enter a pattern to match.") }
        if let f = rule.folder, !(f.hasPrefix("/") || f == "~" || f.hasPrefix("~/")) {
            throw FfiError.Http(status: 400, text: "a rule's folder is an absolute path")
        }
        return store.with { s in
            let verb = rule.effect == .deny ? "Deny" : rule.effect == .ask ? "Ask before" : "Allow"
            let item = RuleItem(
                id: "r-\(UUID().uuidString.prefix(6))", effect: rule.effect, kind: rule.kind,
                pattern: pattern, folder: rule.folder, by: "user", at: Fixtures.ago(0),
                words: "\(verb) \(rule.kind.word.lowercased()) \(pattern)")
            var list = s.rules[personaId] ?? Fixtures.sampleRules(for: personaId)
            list.insert(item, at: 0)
            s.rules[personaId] = list
            return item
        }
    }

    public func removeRule(personaId: String, ruleId: String) async throws {
        store.with { $0.rules[personaId]?.removeAll { $0.id == ruleId } }
    }

    public func asksMode(personaId: String) async throws -> AsksModeKind { store.with { $0.asksMode[personaId] ?? .risky } }

    public func setAsksMode(personaId: String, mode: AsksModeKind) async throws -> AsksModeKind {
        store.with { $0.asksMode[personaId] = mode; return mode }
    }

    public func signins() async throws -> [SignInRow] { store.with { $0.signins } }
    public func checkLogins() async throws {}

    public func loginStart(provider: String, account: String?, addNew: Bool) async throws {
        store.with {
            $0.loginOutput[provider] = "Opening \(provider) sign-in…\nVisit https://auth.example/\(provider)/code and paste the code below."
        }
    }

    public func loginView(provider: String) async throws -> LoginScreen {
        store.with { s in
            LoginScreen(
                state: "running", screen: s.loginOutput[provider] ?? "Waiting for \(provider)…",
                links: ["https://auth.example/\(provider)/code"], why: nil)
        }
    }

    public func loginSend(provider: String, text: String) async throws {
        store.with { s in
            s.loginOutput[provider] = "Signed in."
            if let idx = s.signins.firstIndex(where: { $0.provider == provider }) {
                s.signins[idx].state = .ready
                s.signins[idx].who = "alex@studio.example"
            }
        }
    }

    public func loginCancel(provider: String) async throws { store.with { $0.loginOutput.removeValue(forKey: provider) } }

    public func loginSignout(provider: String, account: String) async throws {
        store.with { s in
            if let idx = s.signins.firstIndex(where: { $0.provider == provider && $0.account == account }) {
                s.signins[idx].state = .signedOut; s.signins[idx].who = nil; s.signins[idx].windows = []
            }
        }
    }

    public func devices() async throws -> [DeviceInfo] { store.with { $0.devices } }

    public func renameDevice(id: String, label: String) async throws -> String {
        store.with { s in if let idx = s.devices.firstIndex(where: { $0.id == id }) { s.devices[idx].label = label }; return label }
    }

    public func removeDevice(id: String) async throws { store.with { $0.devices.removeAll { $0.id == id } } }
    public func pairAsks() async throws -> [PairAskInfo] { store.with { $0.pairAsks } }

    public func pairAnswer(id: String, yes: Bool, passkey: Assertion?) async throws {
        store.with { s in
            if let idx = s.pairAsks.firstIndex(where: { $0.id == id }) {
                let ask = s.pairAsks.remove(at: idx)
                if yes {
                    s.devices.append(DeviceInfo(
                        id: "d-\(id)", label: ask.label, created: Fixtures.ago(0), used: Fixtures.ago(0), me: false, by: ask.label))
                }
            }
        }
    }

    public func openPairCode() async throws -> PairCodeInfo {
        PairCodeInfo(code: "730518", link: "https://mac-studio.local:4747/pair?code=730518", host: "mac-studio.local:4747")
    }

    public func passkeys() async throws -> [PasskeyInfo] { store.with { $0.passkeys } }
    public func removePasskey(id: String) async throws { store.with { $0.passkeys.removeAll { $0.id == id } } }
    public func passkeySignin(assertion: Assertion) async throws -> String { "fixture-token" }
    public func connectors() async throws -> ConnectorsData { store.with { $0.connectors } }

    public func addConnector(catalogue: String) async throws {
        try store.with { s in
            if let idx = s.connectors.catalogue.firstIndex(where: { $0.name == catalogue }) {
                s.connectors.connectors.append(s.connectors.catalogue.remove(at: idx))
            } else if !s.connectors.connectors.contains(where: { $0.name == catalogue && $0.reviewed }) {
                throw FfiError.Http(status: 400, text: "the catalogue has no \(catalogue)")
            }
        }
    }

    public func addConnectorUrl(url: String, name: String?) async throws {
        let item = try Fixtures.customURLConnector(url: url, name: name)
        store.with { s in
            if !s.connectors.connectors.contains(where: { $0.name == item.name }) {
                s.connectors.connectors.append(item)
            }
        }
    }

    public func removeConnector(name: String) async throws {
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == name }) {
                var item = s.connectors.connectors.remove(at: idx)
                item.accounts = []
                if item.reviewed { s.connectors.catalogue.append(item) }
            }
        }
    }

    public func connectorSignin(name: String, account: String, origin: String) async throws -> ConnectorSignInInfo {
        let connector = store.with { s in s.connectors.connectors.first { $0.name == name } }
        if connector?.auth == "none" {
            throw FfiError.Http(status: 400, text: "\(name) needs no sign-in")
        }
        return ConnectorSignInInfo(
            flow: "flow-\(name)", help: "Paste your API token from \(name).", open: "https://auth.example/\(name)", until: "cooee")
    }

    public func connectorToken(name: String, flow: String, value: String) async throws {
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == name }) {
                s.connectors.connectors[idx].accounts = [
                    ConnectorAccountInfo(name: "default", state: "signed_in", why: nil, scopes: ["read"], since: Fixtures.ago(0), personas: []),
                ]
            }
        }
    }

    public func connectorClient(name: String, id: String, secret: String?) async throws {}

    public func connectorFlow(flow: String) async throws -> ConnectorFlowInfo {
        let connector = flow.replacing("flow-", with: "")
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == connector }),
                s.connectors.connectors[idx].accounts.isEmpty
            {
                s.connectors.connectors[idx].accounts = [
                    ConnectorAccountInfo(name: "default", state: "signed_in", why: nil, scopes: ["read"], since: Fixtures.ago(0), personas: []),
                ]
            }
        }
        return ConnectorFlowInfo(state: "signed_in", connector: connector, account: "default", why: nil)
    }

    public func connectorSignout(name: String, account: String) async throws {
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == name }) {
                s.connectors.connectors[idx].accounts.removeAll { $0.name == account }
            }
        }
    }

    private func requireUnlocked() throws {
        if store.with({ $0.terminalLocked }) {
            throw FfiError.Http(status: 403, text: "Unlock with the passkey first.")
        }
    }

    public func unlockTerminal(assertion: Assertion) async throws { store.with { $0.terminalLocked = false } }

    public func terminals() async throws -> [TerminalShellInfo] {
        try requireUnlocked()
        return store.with { $0.terminals }
    }

    public func newShell() async throws -> String {
        try requireUnlocked()
        return store.with { s in
            let name = "owner-\(s.terminals.count + 1)"
            s.terminals.insert(TerminalShellInfo(name: name, owner: true, cmd: "/bin/zsh", state: "running"), at: 0)
            s.screens[name] = ["alex@mac-studio ~ % "]
            return name
        }
    }

    public func terminalInput(name: String, text: String) async throws {
        try requireUnlocked()
        store.with { s in
            var lines = s.screens[name] ?? ["alex@mac-studio ~ % "]
            lines.append((lines.popLast() ?? "") + text)
            s.screens[name] = lines
        }
    }

    public func terminalKeys(name: String, keys: [String]) async throws {
        try requireUnlocked()
        store.with { s in
            var lines = s.screens[name] ?? ["alex@mac-studio ~ % "]
            if keys.contains("enter") { lines.append("alex@mac-studio ~ % ") }
            s.screens[name] = lines
        }
    }

    public func terminalResize(name: String, cols: UInt16, rows: UInt16) async throws { try requireUnlocked() }

    public func terminalClose(name: String) async throws {
        try requireUnlocked()
        store.with { s in
            s.terminals.removeAll { $0.name == name }
            s.screens.removeValue(forKey: name)
        }
    }

    public func terminalScreen(name: String) async throws -> TerminalScreenInfo {
        try requireUnlocked()
        return store.with { TerminalScreenInfo(lines: $0.screens[name] ?? []) }
    }

    public func watchTerminal(name: String, listener: TerminalListener) throws -> TerminalSubscription {
        try requireUnlocked()
        throw Unavailable()
    }
}
