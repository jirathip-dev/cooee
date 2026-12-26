/// How reading one list from the server goes. Calls overlap and answers come in any order, so what the list shows and
/// why it couldn't be read follow the order they were asked in. Call `ask` first, and hand its number in with the outcome.
struct Reading {
    /// Whether the server has said what is in the list, even if that is nothing.
    private(set) var loaded = false
    /// Why the newest call failed. Only a newer answer clears this.
    private(set) var problem: String?
    private(set) var asked = 0
    private var answers = News()
    private var outcomes = News()

    mutating func ask() -> Int {
        asked += 1
        return asked
    }

    /// The list changed on the server: whatever was asked for before now is old. Read the list again after it.
    mutating func changed() {
        answers.passed(asked)
        outcomes.passed(asked)
    }

    /// Whether the answer to call `asked` is to be shown.
    mutating func answered(_ asked: Int) -> Bool {
        guard answers.takes(asked) else { return false }
        loaded = true
        if outcomes.takes(asked) { problem = nil }
        return true
    }

    mutating func failed(_ error: Error, _ asked: Int) {
        if outcomes.takes(asked) { problem = error.localizedDescription }
    }
}

/// Which answers are still news: not one asked for before the last change, or before an answer already shown.
struct News {
    private var seen = 0

    mutating func passed(_ asked: Int) { seen = max(seen, asked) }

    mutating func takes(_ asked: Int) -> Bool {
        guard asked > seen else { return false }
        seen = asked
        return true
    }
}
