import CooeeFFI
import Foundation
import Observation

/// The accounts the bots run on, and the sign-in under way.
@MainActor @Observable
public final class SignInsModel {
    /// The card of one sign-in, from Sign in until it is done, cancelled or closed.
    struct Card {
        let provider: String
        /// The account, or none to add a new one.
        let account: String?
        var screen: LoginScreen
        /// Why the last thing the owner did here failed.
        var problem: String?
        /// Why the last look at the sign-in failed. The next good one clears it.
        var lost: String?
        var busy = false
        /// Whether the owner copied this sign-in's code.
        var copied = false

        /// Whether nothing runs on the Mini any more.
        var over: Bool { [.none, .done, .failed].contains(screen.step) }
        /// Everything that is wrong, each reason once.
        var wrong: [String] {
            [screen.why, problem, lost == problem ? nil : lost].compactMap(\.self)
        }
        var canAnswer: Bool { !busy && [.pasteCode, .pasteAddress].contains(screen.step) }
    }

    public private(set) var rows: [SignInRow] = []
    private(set) var reading = Reading()
    private(set) var card: Card?
    /// What the owner typed or pasted. It stays when it can't be sent.
    var answer = ""
    /// The account that couldn't be signed out, and why.
    private(set) var kept: (id: String, why: String)?

    @ObservationIgnored private let service: SignInService?
    @ObservationIgnored private let pause: @MainActor () async -> Void
    @ObservationIgnored private var poll: Task<Void, Never>?

    /// `pause` waits between two looks at an open sign-in.
    public init(
        service: SignInService?,
        pause: @escaping @MainActor () async -> Void = { try? await Task.sleep(for: .seconds(1)) }
    ) {
        self.service = service
        self.pause = pause
    }

    /// How many accounts a bot can't work without until the owner signs in.
    var needsSignInCount: Int { rows.count { $0.needsSignIn } }
    var signedInCount: Int { rows.count { $0.state == .ready || $0.state == .limited } }

    public func stopPolling() {
        poll?.cancel()
        poll = nil
    }

    /// Loads the accounts, and goes on following a sign-in that Settings was closed on.
    public func load() async {
        guard let service else { return }
        let asked = reading.ask()
        do {
            let read = try await service.signins()
            if reading.answered(asked) { rows = read }
        } catch {
            reading.failed(error, asked)
        }
        if let card, !card.over, poll == nil { follow() }
    }

    /// Asks the Mini to read every account again, and shows what it read.
    func check(after pause: Duration = .seconds(5)) async {
        guard let service, (try? await service.checkLogins()) != nil else { return }
        try? await Task.sleep(for: pause)
        guard !Task.isCancelled else { return }
        let asked = reading.ask()
        if let read = try? await service.signins(), reading.answered(asked) { rows = read }
    }

    /// Signs in to `account` of `provider`, or to a new account without one.
    func start(provider: String, account: String?) async {
        if let card, !card.over {
            self.card?.problem = "Finish or cancel this sign-in first."
            return
        }
        await open(provider: provider, account: account)
    }

    /// Starts the failed or stuck sign-in over, for the same account.
    func again() async {
        guard let old = card, !old.busy else { return }
        if !old.over, await !tell({ try await $0.loginCancel(provider: old.provider) }) { return }
        await open(provider: old.provider, account: old.account)
    }

    /// Notes that the owner copied the card's code. The next sign-in's code starts as not copied.
    func copied() { card?.copied = true }

    /// Hands over the code or address in `answer`.
    func send() async {
        guard let card, card.canAnswer else { return }
        let text = answer
        if await tell({ try await $0.loginSend(provider: card.provider, text: text) }) { answer = "" }
    }

    /// Cancels the sign-in, or closes the card of one that failed.
    func cancel() async {
        guard let card, !card.busy else { return }
        if await tell({ try await $0.loginCancel(provider: card.provider) }) { close() }
        await load()
    }

    func signOut(_ row: SignInRow) async {
        guard let service else { return }
        kept = nil
        do {
            try await service.loginSignout(provider: row.provider, account: row.account)
            reading.changed()
            await load()
        } catch {
            kept = (row.id, error.localizedDescription)
        }
    }

    private func open(provider: String, account: String?) async {
        guard let service else { return }
        close()
        card = Card(provider: provider, account: account, screen: loginOpening(provider: provider))
        do {
            try await service.loginStart(provider: provider, account: account, addNew: account == nil)
            follow()
        } catch {
            card?.screen.step = .failed
            card?.screen.says = ""
            card?.screen.why = error.localizedDescription
        }
    }

    private func close() {
        stopPolling()
        card = nil
        answer = ""
    }

    /// Makes a call the card waits for, and shows in it why the call failed.
    private func tell(_ call: (SignInService) async throws -> Void) async -> Bool {
        guard let service else { return false }
        card?.busy = true
        card?.problem = nil
        defer { card?.busy = false }
        do {
            try await call(service)
            return true
        } catch {
            card?.problem = error.localizedDescription
            return false
        }
    }

    private func follow() {
        stopPolling()
        poll = Task { [weak self, pause] in
            while !Task.isCancelled, await self?.look() == true {
                await pause()
            }
        }
    }

    /// Reads where the sign-in stands. False once there is nothing more to follow.
    private func look() async -> Bool {
        guard let service, let provider = card?.provider else { return false }
        do {
            let screen = try await service.loginView(provider: provider)
            guard !Task.isCancelled, let shown = card else { return false }
            card?.lost = nil
            if screen.step != shown.screen.step { card?.problem = nil }
            card?.screen = screen
            if screen.step == .done || screen.step == .none {
                close()
                reading.changed()
                await load()
            }
            return card?.over == false
        } catch {
            if !Task.isCancelled { card?.lost = error.localizedDescription }
            return !Task.isCancelled
        }
    }
}
