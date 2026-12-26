// What the demo server holds. Each feature fills its own part from its `Fixtures+<Name>.swift`.
import CooeeFFI
import Foundation

internal final class FixtureStore: @unchecked Sendable {
    private let lock = NSLock()
    var groups = [Fixtures.trip]
    var personas: [PersonaDetail] = Fixtures.personaDetails()
    var routines: [String: [RoutineItem]] = Fixtures.sampleRoutines()
    var routineSheets: [String: RoutineSheet] = Fixtures.sampleRoutineSheets()
    var notes: [String: [MemoryNote]] = Fixtures.sampleNotes()
    var skills: [String: [SkillDraft]] = Fixtures.sampleSkills()
    var library: [SkillDraft] = Fixtures.sampleLibrary()
    var rules: [String: [RuleItem]] = [:]
    var asksMode: [String: AsksModeKind] = [:]
    var signins: [SignInRow] = Fixtures.sampleSignIns()
    var devices: [DeviceInfo] = Fixtures.sampleDevices()
    var pairAsks: [PairAskInfo] = Fixtures.samplePairAsks()
    var passkeys: [PasskeyInfo] = Fixtures.samplePasskeys()
    var connectors: ConnectorsData = Fixtures.sampleConnectors()
    /// Keeps a panel answer on its way, after the server has read it.
    var panelOnItsWay: (@Sendable () async -> Void)?
    /// The same for the connectors. It may also lose the answer.
    var connectorsOnTheirWay: (@Sendable () async throws -> Void)?
    var connectorSignIn: String?
    var connectorRefusal: String?
    var flowAnswers: [FlowAnswer] = []
    var flowsAsked = 0
    var login: (provider: String, account: String)?

    @discardableResult
    func with<T>(_ body: (FixtureStore) throws -> T) rethrows -> T {
        lock.lock()
        defer { lock.unlock() }
        return try body(self)
    }
}
