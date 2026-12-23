// Wave 7 service surface (Persona Panel, Agent Picker, Rules, Sign-ins, Devices, Connectors, Shed Terminal):
// `CooeeClient` conforms directly via UniFFI; `FixtureService` answers in-memory for demos, previews and tests.
import CooeeFFI
import Foundation

public protocol PanelService: ChatService {
    // Personas, Panel, Agents & Models
    func personas() async throws -> [PersonaDetail]
    func persona(id: String) async throws -> PersonaDetail
    func savePersona(draft: PersonaDetail) async throws -> PersonaDetail
    func deletePersona(id: String) async throws
    func personaPanel(id: String) async throws -> PersonaPanelData
    func agents() async throws -> [AgentOption]
    func models() async throws -> [ModelOffer]
    func addMemory(personaId: String, text: String) async throws -> MemoryNote?
    func deleteMemory(personaId: String, noteId: String) async throws
    func clearMemory(personaId: String) async throws
    func setPersonaConnectors(personaId: String, picks: [ConnectorPick]) async throws -> PersonaDetail
    func addLibrarySkill(personaId: String, name: String) async throws -> PersonaPanelData
    func teachPersona(personaId: String, thread: String, action: String) async throws
    func setRoutinePaused(id: String, paused: Bool) async throws
    func deleteRoutine(id: String) async throws

    // Rules & Permission Mode
    func rules(personaId: String) async throws -> [RuleItem]
    func addRule(personaId: String, rule: NewRuleInput) async throws -> RuleItem
    func removeRule(personaId: String, ruleId: String) async throws
    func asksMode(personaId: String) async throws -> AsksModeKind
    func setAsksMode(personaId: String, mode: AsksModeKind) async throws -> AsksModeKind

    // Sign-ins, Devices, Pairing Approvals & Passkeys
    func signins() async throws -> [SignInRow]
    func checkLogins() async throws
    func loginStart(provider: String, account: String?, addNew: Bool) async throws
    func loginView(provider: String) async throws -> LoginScreen
    func loginSend(provider: String, text: String) async throws
    func loginCancel(provider: String) async throws
    func loginSignout(provider: String, account: String) async throws
    func devices() async throws -> [DeviceInfo]
    func renameDevice(id: String, label: String) async throws -> String
    func removeDevice(id: String) async throws
    func pairAsks() async throws -> [PairAskInfo]
    func pairAnswer(id: String, yes: Bool, passkey: Assertion?) async throws
    func openPairCode() async throws -> PairCodeInfo
    func passkeys() async throws -> [PasskeyInfo]
    func removePasskey(id: String) async throws
    func passkeySignin(assertion: Assertion) async throws -> String

    // Connectors
    func connectors() async throws -> ConnectorsData
    func addConnector(catalogue: String) async throws
    func addConnectorUrl(url: String, name: String?) async throws
    func removeConnector(name: String) async throws
    func connectorSignin(name: String, account: String, origin: String) async throws -> ConnectorSignInInfo
    func connectorToken(name: String, flow: String, value: String) async throws
    func connectorClient(name: String, id: String, secret: String?) async throws
    func connectorFlow(flow: String) async throws -> ConnectorFlowInfo
    func connectorSignout(name: String, account: String) async throws

    // Shed Terminal
    func unlockTerminal(assertion: Assertion) async throws
    func terminals() async throws -> [TerminalShellInfo]
    func newShell() async throws -> String
    func terminalInput(name: String, text: String) async throws
    func terminalKeys(name: String, keys: [String]) async throws
    func terminalResize(name: String, cols: UInt16, rows: UInt16) async throws
    func terminalClose(name: String) async throws
    func terminalScreen(name: String) async throws -> TerminalScreenInfo
    func watchTerminal(name: String, listener: TerminalListener) throws -> TerminalSubscription
}

extension CooeeClient: PanelService {}
