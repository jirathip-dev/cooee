// What this device knows of the connectors, and of the ones each bot may use. Settings and the bot panels share one, so
// what the owner turns off or removes in one is never sent back by the other.
import CooeeFFI
import Observation

@MainActor @Observable
public final class ConnectorsStore {
    private(set) var data = ConnectorsData(catalogue: [], connectors: [])
    private(set) var reading = Reading()
    @ObservationIgnored private var bots: [String: BotPicks] = [:]

    public init() {}

    private var asked: Int { reading.asked }

    /// Call it before asking the server, and hand the number in with the answer.
    func ask() -> Int { reading.ask() }

    /// Whether `data` was still news, and is shown now.
    @discardableResult
    func keep(_ data: ConnectorsData, asked: Int) -> Bool {
        guard reading.answered(asked) else { return false }
        self.data = data
        return true
    }

    func failed(_ error: Error, asked: Int) { reading.failed(error, asked) }

    /// The connectors changed on the server: an answer asked for before now is old.
    func changed() { reading.changed() }

    func bot(_ id: String) -> BotPicks {
        if let known = bots[id] { return known }
        let fresh = BotPicks()
        bots[id] = fresh
        return fresh
    }

    /// `bot` was saved: an answer asked for before now is old.
    func saved(_ picks: [ConnectorPick], of bot: BotPicks) {
        bot.news.passed(asked)
        bot.saved = picks
    }

    /// Forgets a connector that was removed: no bot has it any more, and its accounts are gone.
    func forget(_ connector: String) {
        changed()
        data.connectors.removeAll { $0.name == connector }
        for bot in bots.values {
            bot.news.passed(asked)
            bot.now.removeAll { $0.server == connector }
            bot.saved.removeAll { $0.server == connector }
            bot.had.removeAll { $0.server == connector }
        }
    }
}

/// What one bot may use: as shown, as saved, and what it last had of each connector.
@MainActor @Observable
final class BotPicks {
    fileprivate(set) var now: [ConnectorPick] = []
    var problem: (connector: String, why: String)?
    var saving = false
    @ObservationIgnored fileprivate(set) var saved: [ConnectorPick] = []
    /// One turned on again gets its account and tools back from here.
    @ObservationIgnored fileprivate(set) var had: [ConnectorPick] = []
    /// The connector changed last. A save that is refused undoes its change, so the reason shows there.
    @ObservationIgnored private var last = ""
    @ObservationIgnored fileprivate var news = News()

    func show(_ picks: [ConnectorPick], asked: Int) {
        guard !saving, news.takes(asked) else { return }
        now = picks
        saved = picks
        problem = nil
    }

    func choose(_ change: PickChange, of connectors: [ConnectorInfo]) {
        last = change.connector
        problem = nil
        had = had.filter { old in !now.contains { $0.server == old.server } } + now
        now = picked(connectors: connectors, picks: now, had: had, change: change)
    }

    /// Shows what the server has, unless the owner chose again while `sent` was saved.
    func settle(after sent: [ConnectorPick]) {
        if now == sent { now = saved }
    }

    func refused(_ why: String) {
        now = saved
        problem = (last, why)
    }
}

extension PickChange {
    fileprivate var connector: String {
        switch self {
        case .use(let connector, _), .account(let connector, _), .tool(let connector, _, _): connector
        }
    }
}
