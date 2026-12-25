import CooeeFFI
import Foundation
import Observation

/// The accounts the agents run on, and the sign-in under way.
@MainActor @Observable
public final class SignInsModel {
    public private(set) var rows: [SignInRow] = []
    public private(set) var checking = false
    public private(set) var activeProvider: String?
    public private(set) var screen: LoginScreen?
    public private(set) var busy = false
    public private(set) var problem: String?

    @ObservationIgnored private let service: SignInService?
    @ObservationIgnored private var poll: Task<Void, Never>?

    public init(service: SignInService?) {
        self.service = service
    }

    public func stopPolling() {
        poll?.cancel()
        poll = nil
    }

    public func load() async {
        guard let service else { return }
        do {
            rows = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func check() async {
        guard let service else { return }
        checking = true
        defer { checking = false }
        do {
            try await service.checkLogins()
            rows = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func start(provider: String, account: String?, addNew: Bool) async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.loginStart(provider: provider, account: account, addNew: addNew)
            activeProvider = provider
            screen = try await service.loginView(provider: provider)
            problem = nil
            beginPoll(provider: provider)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func sendCode(_ text: String) async {
        guard let service, let provider = activeProvider else { return }
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        do {
            try await service.loginSend(provider: provider, text: trimmed)
            screen = try await service.loginView(provider: provider)
            rows = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func cancel() async {
        poll?.cancel()
        poll = nil
        let provider = activeProvider
        activeProvider = nil
        screen = nil
        guard let service, let provider else { return }
        try? await service.loginCancel(provider: provider)
    }

    public func signOut(provider: String, account: String) async {
        guard let service else { return }
        do {
            try await service.loginSignout(provider: provider, account: account)
            rows = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    private func beginPoll(provider: String) {
        poll?.cancel()
        poll = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(900))
                guard let self, let service = self.service, self.activeProvider == provider else { return }
                if let view = try? await service.loginView(provider: provider) {
                    self.screen = view
                    if view.state != "running" {
                        await self.load()
                        if view.state == "none" || view.why == "the login command finished" {
                            self.activeProvider = nil
                        }
                        return
                    }
                }
            }
        }
    }
}
