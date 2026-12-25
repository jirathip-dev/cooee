import CooeeFFI
import Foundation
import Observation

/// Connectors on the server, and the account sign-in under way.
@MainActor @Observable
public final class ConnectorsModel {
    public private(set) var data = ConnectorsData(catalogue: [], connectors: [])
    public private(set) var activeSignIn: (name: String, info: ConnectorSignInInfo)?
    public private(set) var flowState: ConnectorFlowInfo?
    /// A connector just signed in to, whose "which bots may use it" sheet is still to open.
    public var attachAfterConnect: String?
    public private(set) var busy = false
    public private(set) var problem: String?

    @ObservationIgnored private let service: ConnectorService?
    @ObservationIgnored private var poll: Task<Void, Never>?

    public init(service: ConnectorService?) {
        self.service = service
    }

    /// How many connectors have an account that needs sign-in.
    public var needsSignInCount: Int { data.connectors.filter(\.needsSignIn).count }

    public func stopPolling() {
        poll?.cancel()
        poll = nil
    }

    public func load() async {
        guard let service else { return }
        do {
            data = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Adds a reviewed catalogue entry by slug, or routes `http(s)://…` URL inputs to custom MCP server creation.
    public func add(_ target: String) async {
        let trimmed = target.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        if trimmed.contains("://") {
            await addURL(trimmed)
            return
        }
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.addConnector(catalogue: trimmed)
            data = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func addURL(_ url: String, name: String? = nil) async {
        let trimmed = url.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let service, !trimmed.isEmpty else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.addConnectorUrl(url: trimmed, name: name)
            data = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func remove(_ name: String) async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.removeConnector(name: name)
            data = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func startSignIn(name: String, account: String) async -> ConnectorSignInInfo? {
        guard let service else { return nil }
        busy = true
        defer { busy = false }
        let origin = Self.serverOrigin(from: service.serverURL)
        do {
            let info = try await service.connectorSignin(name: name, account: account, origin: origin)
            activeSignIn = (name, info)
            problem = nil
            if info.open != nil { beginPoll(flow: info.flow, name: name) }
            return info
        } catch {
            problem = error.localizedDescription
            return nil
        }
    }

    /// Resolves an OAuth flow immediately when `ASWebAuthenticationSession` or `cooee://connector?flow=…` returns.
    public func completeSignIn(flow: String) async {
        guard let service, !flow.isEmpty else { return }
        poll?.cancel()
        poll = nil
        do {
            let state = try await service.connectorFlow(flow: flow)
            await applyFlowState(state, flow: flow, fallbackName: activeSignIn?.name ?? state.connector)
        } catch {
            problem = error.localizedDescription
            activeSignIn = nil
        }
    }

    public func cancelSignIn() {
        poll?.cancel()
        poll = nil
        activeSignIn = nil
    }

    public func failSignIn(_ message: String) {
        poll?.cancel()
        poll = nil
        activeSignIn = nil
        problem = message
    }

    public func submitToken(name: String, flow: String, value: String) async -> Bool {
        guard let service else { return false }
        do {
            try await service.connectorToken(name: name, flow: flow, value: value)
            activeSignIn = nil
            data = try await service.connectors()
            attachAfterConnect = name
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    public func saveClient(name: String, id: String, secret: String?) async -> Bool {
        guard let service else { return false }
        do {
            try await service.connectorClient(name: name, id: id, secret: secret)
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    public func signOut(name: String, account: String) async {
        guard let service else { return }
        do {
            try await service.connectorSignout(name: name, account: account)
            data = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    private func beginPoll(flow: String, name: String) {
        poll?.cancel()
        poll = Task { [weak self] in
            for _ in 0..<90 {
                try? await Task.sleep(for: .seconds(1))
                guard !Task.isCancelled, let self, let service = self.service else { return }
                if let state = try? await service.connectorFlow(flow: flow) {
                    if await self.applyFlowState(state, flow: flow, fallbackName: name, pollOnWaiting: false) {
                        return
                    }
                }
            }
        }
    }

    @discardableResult
    private func applyFlowState(
        _ state: ConnectorFlowInfo,
        flow: String,
        fallbackName: String,
        pollOnWaiting: Bool = true
    ) async -> Bool {
        flowState = state
        let target = state.connector.isEmpty ? fallbackName : state.connector
        if state.state == "signed_in" {
            activeSignIn = nil
            problem = nil
            await load()
            if !target.isEmpty { attachAfterConnect = target }
            return true
        }
        if state.state == "failed" || state.state == "expired" {
            problem = state.why ?? "Sign-in did not finish."
            activeSignIn = nil
            return true
        }
        if pollOnWaiting {
            beginPoll(flow: flow, name: target)
        }
        return false
    }

    internal static func serverOrigin(from url: URL?) -> String {
        guard let url, let scheme = url.scheme, let host = url.host() else {
            return "https://localhost"
        }
        if let port = url.port { return "\(scheme)://\(host):\(port)" }
        return "\(scheme)://\(host)"
    }
}
