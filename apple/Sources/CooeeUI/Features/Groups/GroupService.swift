import CooeeFFI

/// Making a group, and who is in it.
protocol GroupService: AnyObject, Sendable {
    func createGroup(title: String, members: [String], randomId: String) async throws -> String
    func seatBot(thread: String, bot: String, at: UInt32?) async throws
    func unseatBot(thread: String, bot: String) async throws
}

extension CooeeClient: GroupService {}

/// How many bots a group holds.
enum GroupSize {
    static let fewest = 2
    static let most = 5
}

extension Seated: @retroactive Identifiable {
    init(_ bot: PersonaCard) {
        self.init(id: bot.id, name: bot.name, bird: bot.bird, job: bot.job, handle: "")
    }
}
