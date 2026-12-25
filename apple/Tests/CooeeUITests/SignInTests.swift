// Signing in to and out of the Mini's accounts, against a server that can refuse.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

@MainActor private final class Mini: SignInService {
    var screen = Fixtures.signInScreen("claude")
    var refuse: String?
    /// Why every look at the sign-in fails, while other calls work.
    var unseen: String?
    var sent: [String] = []
    var started: [String?] = []
    var cancelled = 0
    var listed = 0
    var looked = 0

    private func answer() throws { if let refuse { throw Refusal(why: refuse) } }

    func signins() async throws -> [SignInRow] {
        listed += 1
        return Fixtures.sampleSignIns()
    }
    func checkLogins() async throws {}
    func loginStart(provider: String, account: String?, addNew: Bool) async throws {
        try answer()
        #expect(addNew == (account == nil))
        started.append(account)
    }
    func loginView(provider: String) async throws -> LoginScreen {
        looked += 1
        if let unseen { throw Refusal(why: unseen) }
        try answer()
        return screen
    }
    func loginSend(provider: String, text: String) async throws {
        try answer()
        sent.append(text)
    }
    func loginCancel(provider: String) async throws {
        try answer()
        cancelled += 1
    }
    func loginSignout(provider: String, account: String) async throws { try answer() }
}

private struct Refusal: LocalizedError {
    let why: String
    var errorDescription: String? { why }
}

@MainActor private func until(_ met: () -> Bool) async {
    for _ in 0..<10_000 where !met() { await Task.yield() }
}

@MainActor @Test func aSignInFollowsTheMiniAndItsCardClosesByItself() async {
    let mini = Mini()
    let model = SignInsModel(service: mini, pause: { await Task.yield() })
    await model.load()
    #expect(model.rows.map(\.name) == ["Claude", "ChatGPT", "Gemini"])
    await model.start(provider: "claude", account: "work")
    await until { model.card?.canAnswer == true }
    #expect(model.card?.screen.title == "Sign in to Claude")
    model.answer = "abc#123"
    await model.send()
    #expect(mini.sent == ["abc#123"] && model.answer.isEmpty)
    let before = mini.listed
    mini.screen.step = .done
    await until { model.card == nil }
    await until { mini.listed > before }
    #expect(model.card == nil && mini.listed > before)
}

@MainActor @Test func aRefusedCodeSaysWhyInTheCardAndStaysTyped() async {
    let mini = Mini()
    let gate = AsyncStream.makeStream(of: Void.self)
    let model = SignInsModel(service: mini, pause: { for await _ in gate.stream {} })
    await model.start(provider: "claude", account: "work")
    await until { model.card?.canAnswer == true }
    mini.refuse = "Paste the code first."
    model.answer = "abc"
    await model.send()
    #expect(model.answer == "abc")
    #expect(model.card?.problem == "Paste the code first." && model.card?.busy == false)
    await model.cancel()
    #expect(model.card != nil, "it still runs on the Mini")
    await model.start(provider: "codex", account: "default")
    #expect(model.card?.provider == "claude")
    mini.refuse = nil
    await model.cancel()
    #expect(model.card == nil && model.answer.isEmpty && mini.cancelled == 1)
}

@MainActor @Test func aLostConnectionShowsUntilTheNextGoodLookAndARefusalStays() async {
    let mini = Mini()
    let model = SignInsModel(service: mini, pause: { await Task.yield() })
    await model.start(provider: "claude", account: "work")
    await until { model.card?.canAnswer == true }
    await model.start(provider: "codex", account: "default")
    let refused = "Finish or cancel this sign-in first."
    #expect(model.card?.wrong == [refused])
    mini.unseen = "no answer"
    await until { model.card?.lost != nil }
    #expect(model.card?.wrong == [refused, "no answer"])
    mini.unseen = nil
    await until { model.card?.lost == nil }
    #expect(model.card?.wrong == [refused] && model.card?.canAnswer == true)
    model.stopPolling()
}

@MainActor @Test func aCodeTheProviderRefusedAsksForAnotherAndSaysWhy() async {
    let mini = Mini()
    let model = SignInsModel(service: mini, pause: { await Task.yield() })
    await model.start(provider: "claude", account: "work")
    await until { model.card?.canAnswer == true }
    model.answer = "abc"
    await model.send()
    mini.screen.step = .checking
    await until { model.card?.canAnswer == false }
    mini.screen.step = .pasteCode
    mini.screen.why = "Claude didn’t accept that."
    await until { model.card?.canAnswer == true }
    #expect(model.card?.wrong == ["Claude didn’t accept that."] && model.answer.isEmpty)
    model.answer = "abc#123"
    await model.send()
    #expect(mini.sent == ["abc", "abc#123"])
    model.stopPolling()
}

@MainActor @Test func aSignInThatFailsSaysWhyAndStartsAgainForTheSameAccount() async {
    let mini = Mini()
    let model = SignInsModel(service: mini, pause: { await Task.yield() })
    mini.refuse = "Sign in on the Mini itself."
    await model.start(provider: "claude", account: nil)
    #expect(model.card?.screen.step == .failed && model.card?.screen.says == "")
    #expect(model.card?.screen.why == "Sign in on the Mini itself.")
    mini.refuse = nil
    mini.screen.step = .unclear
    await model.again()
    await until { model.card?.screen.step == .unclear }
    #expect(mini.started == [nil] && mini.cancelled == 0)
    await model.again()
    #expect(mini.started == [nil, nil] && mini.cancelled == 1, "a stuck one is cancelled first")
    model.stopPolling()
}

@MainActor @Test func aNewCodeIsNotCopiedYetWhenTheLastOneWas() async {
    let mini = Mini()
    mini.screen = Fixtures.signInScreen("codex")
    let model = SignInsModel(service: mini, pause: { await Task.yield() })
    await model.start(provider: "codex", account: "default")
    await until { model.card?.screen.step == .enterCode }
    #expect(model.card?.copied == false)
    model.copied()
    let looked = mini.looked
    await until { mini.looked > looked + 1 }
    #expect(model.card?.copied == true, "looking again keeps it")
    mini.screen.step = .failed
    await until { model.card?.over == true }
    mini.screen.step = .enterCode
    mini.screen.code = "NEW0-CODE"
    await model.again()
    await until { model.card?.screen.code == "NEW0-CODE" }
    #expect(model.card?.screen.code == "NEW0-CODE" && model.card?.copied == false)
    model.stopPolling()
}

@MainActor @Test func aSignInGoesOnWhenSettingsOpensAgain() async {
    let mini = Mini()
    let model = SignInsModel(service: mini, pause: { await Task.yield() })
    await model.start(provider: "claude", account: "work")
    model.stopPolling()
    mini.screen.step = .done
    await model.load()
    await until { model.card == nil }
    #expect(model.card == nil)
}

@MainActor @Test func signingOutSaysWhichBotsUseTheAccountAndARefusalShowsAtItsRow() async {
    let mini = Mini()
    let model = SignInsModel(service: mini)
    await model.load()
    let row = model.rows[0]
    #expect(row.signOutSays.hasPrefix("Chief and Planner use this account"))
    mini.refuse = "Sign out of Claude on the Mini itself."
    await model.signOut(row)
    #expect(model.kept?.id == row.id && model.kept?.why == "Sign out of Claude on the Mini itself.")
    mini.refuse = nil
    await model.signOut(row)
    #expect(model.kept == nil)
}
