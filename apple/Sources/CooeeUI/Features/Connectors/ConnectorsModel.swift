import CooeeFFI
import Foundation
import Observation

/// Connectors on the server, and the account sign-in under way.
@MainActor @Observable
public final class ConnectorsModel {
    /// One sign-in. `info` is missing until the server has answered.
    public struct SignIn {
        public let name: String
        public let account: String
        public internal(set) var info: ConnectorSignInInfo?
        let id = UUID()
    }

    public private(set) var activeSignIn: SignIn?
    /// A connector just signed in to, whose "which bots may use it" sheet is still to open.
    public var attachAfterConnect: String?
    public private(set) var busy = false
    public private(set) var problem: String?
    /// The connector `problem` is about; empty for an address that was typed.
    public private(set) var problemAt = ""

    @ObservationIgnored let service: PanelService?
    @ObservationIgnored let store: ConnectorsStore
    @ObservationIgnored private(set) var poll: Task<Void, Never>?
    @ObservationIgnored private let pause: Duration

    public init(service: PanelService?, store: ConnectorsStore = ConnectorsStore(), pause: Duration = .seconds(1)) {
        self.service = service
        self.store = store
        self.pause = pause
    }

    public var data: ConnectorsData { store.data }

    /// How many connectors have an account that needs sign-in.
    public var needsSignInCount: Int {
        data.connectors.filter { connectorLine(connector: $0).signIn != nil }.count
    }

    /// Why the last call about `name` failed.
    public func why(_ name: String) -> String? { problemAt == name ? problem : nil }

    /// What a page of connectors says above or below its list.
    var listProblem: String? { why("") ?? store.reading.problem }

    public func clearProblem() { problem = nil }

    public func stopPolling() {
        poll?.cancel()
        poll = nil
    }

    public func load() async {
        guard let service else { return }
        let asked = store.ask()
        do {
            if store.keep(try await service.connectors(), asked: asked), problemAt.isEmpty { problem = nil }
        } catch {
            store.failed(error, asked: asked)
        }
    }

    /// Adds a reviewed one by its name, or any by its address. Answers its name, or nil when it was not added.
    @discardableResult
    public func add(_ target: String) async -> String? {
        let target = target.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !target.isEmpty else { return nil }
        let known = data.catalogue.contains { $0.name == target }
        var added: String?
        _ = await change(at: known ? target : "") { service in
            added = known
                ? try await service.addConnector(catalogue: target)
                : try await service.addConnectorUrl(url: target, name: nil)
        }
        return added
    }

    @discardableResult
    public func remove(_ name: String) async -> Bool {
        await change(at: name) {
            try await $0.removeConnector(name: name)
            store.forget(name)
        }
    }

    @discardableResult
    public func signOut(name: String, account: String) async -> Bool {
        await change(at: name) { try await $0.connectorSignout(name: name, account: account) }
    }

    public func saveClient(name: String, id: String, secret: String) async -> Bool {
        let secret = secret.trimmingCharacters(in: .whitespacesAndNewlines)
        let id = id.trimmingCharacters(in: .whitespacesAndNewlines)
        return await change(at: name) {
            try await $0.connectorClient(name: name, id: id, secret: secret.isEmpty ? nil : secret)
        }
    }

    /// Makes one change at a time, then reads the list again. Says why when the change can't be made.
    private func change(at name: String, _ make: (PanelService) async throws -> Void) async -> Bool {
        guard let service, !busy else { return false }
        busy = true
        problem = nil
        defer { busy = false }
        do {
            try await make(service)
            store.changed()
        } catch {
            fail(error, at: name)
            return false
        }
        await load()
        return true
    }

    private func fail(_ error: Error, at name: String) {
        problem = error.localizedDescription
        problemAt = name
    }

    /// Starts signing in. Nil when it can't start, or was cancelled before the server answered.
    public func startSignIn(name: String, account: String) async -> ConnectorSignInInfo? {
        guard let service else { return nil }
        stopPolling()
        problem = nil
        let mine = SignIn(name: name, account: account)
        activeSignIn = mine
        do {
            let info = try await service.connectorSignin(name: name, account: account)
            guard activeSignIn?.id == mine.id else { return nil }
            activeSignIn?.info = info
            if info.open != nil { follow(info.flow) }
            return info
        } catch {
            if activeSignIn?.id == mine.id {
                activeSignIn = nil
                fail(error, at: name)
            }
            return nil
        }
    }

    /// Asks how a sign-in went as soon as the browser is back, then keeps asking until it is over.
    public func completeSignIn(flow: String) async {
        guard service != nil, !flow.isEmpty else { return }
        stopPolling()
        if await !heard(flow) { follow(flow) }
    }

    public func cancelSignIn() {
        stopPolling()
        activeSignIn = nil
    }

    public func failSignIn(_ message: String) {
        let name = activeSignIn?.name ?? ""
        cancelSignIn()
        problem = message
        problemAt = name
    }

    /// Saves a pasted token. A flow the server refused once may be over, so the next try starts another.
    public func submitToken(_ value: String) async -> Bool {
        guard let service, let signIn = activeSignIn, let info = signIn.info, !busy else { return false }
        let again = problem != nil
        busy = true
        problem = nil
        defer { busy = false }
        do {
            var flow = info.flow
            if again {
                flow = try await service.connectorSignin(name: signIn.name, account: signIn.account).flow
            }
            let value = value.trimmingCharacters(in: .whitespacesAndNewlines)
            try await service.connectorToken(name: signIn.name, flow: flow, value: value)
            store.changed()
        } catch {
            fail(error, at: signIn.name)
            return false
        }
        activeSignIn = nil
        await load()
        attachAfterConnect = signIn.name
        return true
    }

    private func follow(_ flow: String) {
        poll = Task { [weak self, pause] in
            while !Task.isCancelled {
                try? await Task.sleep(for: pause)
                guard !Task.isCancelled, let self else { return }
                if await self.heard(flow) { return }
            }
        }
    }

    /// Whether the sign-in is over. A lost connection is not the end of it; a flow the server doesn't know is.
    private func heard(_ flow: String) async -> Bool {
        guard let service else { return true }
        do {
            let state = try await service.connectorFlow(flow: flow)
            guard !Task.isCancelled else { return true }
            switch state.state {
            case "waiting":
                return false
            case "signed_in":
                activeSignIn = nil
                problem = nil
                store.changed()
                await load()
                if !state.connector.isEmpty { attachAfterConnect = state.connector }
            default:
                activeSignIn = nil
                problem = state.why ?? "The sign-in did not finish."
                problemAt = state.connector
            }
            return true
        } catch FfiError.Network, FfiError.Decode {
            return Task.isCancelled
        } catch {
            guard !Task.isCancelled else { return true }
            failSignIn(error.localizedDescription)
            return true
        }
    }
}
