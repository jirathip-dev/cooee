// Connectors operations on `SettingsModel`: catalogue/URL add & remove, OAuth/token/owner-client sign-in, flow completion & polling.
import CooeeFFI
import Foundation

extension ConnectorInfo {
    /// Whether this connector requires an account sign-in (`oauth` or `token`, not `none`).
    public var requiresSignIn: Bool { auth != "none" }

    /// Whether a connected server currently needs sign-in.
    public var needsSignIn: Bool {
        requiresSignIn && (accounts.isEmpty || accounts.contains { $0.state != "signed_in" })
    }

    /// Clean provenance subtitle without dangling separators for typed URL or local command servers.
    public var subtitleLine: String {
        if !publisher.isEmpty && !host.isEmpty { return "\(publisher) · \(host)" }
        if source == "typed" { return host.isEmpty ? "Not reviewed" : "Not reviewed · \(host)" }
        if source == "command" { return "Command on this Mac" }
        return [publisher, host].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

extension SettingsModel {
    public func loadConnectors() async {
        guard let service else { return }
        do {
            connectors = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Adds a reviewed catalogue entry by slug, or routes `http(s)://…` URL inputs to custom MCP server creation.
    public func addConnector(_ target: String) async {
        let trimmed = target.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        if trimmed.contains("://") {
            await addConnectorURL(trimmed)
            return
        }
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.addConnector(catalogue: trimmed)
            connectors = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func addConnectorURL(_ url: String, name: String? = nil) async {
        let trimmed = url.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let service, !trimmed.isEmpty else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.addConnectorUrl(url: trimmed, name: name)
            connectors = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func removeConnector(_ name: String) async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.removeConnector(name: name)
            connectors = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func startConnectorSignIn(name: String, account: String) async -> ConnectorSignInInfo? {
        guard let service else { return nil }
        busy = true
        defer { busy = false }
        let origin = Self.serverOrigin(from: service.serverURL)
        do {
            let info = try await service.connectorSignin(name: name, account: account, origin: origin)
            activeSignIn = (name, info)
            problem = nil
            if info.open != nil { beginFlowPoll(flow: info.flow, name: name) }
            return info
        } catch {
            problem = error.localizedDescription
            return nil
        }
    }

    /// Resolves an OAuth flow immediately when `ASWebAuthenticationSession` or `cooee://connector?flow=…` returns.
    public func completeConnectorFlow(flow: String) async {
        guard let service, !flow.isEmpty else { return }
        flowPoll?.cancel()
        flowPoll = nil
        do {
            let state = try await service.connectorFlow(flow: flow)
            await applyFlowState(state, flow: flow, fallbackName: activeSignIn?.name ?? state.connector)
        } catch {
            problem = error.localizedDescription
            activeSignIn = nil
        }
    }

    public func cancelConnectorSignIn() {
        flowPoll?.cancel()
        flowPoll = nil
        activeSignIn = nil
    }

    public func failConnectorSignIn(_ message: String) {
        flowPoll?.cancel()
        flowPoll = nil
        activeSignIn = nil
        problem = message
    }

    public func submitConnectorToken(name: String, flow: String, value: String) async -> Bool {
        guard let service else { return false }
        do {
            try await service.connectorToken(name: name, flow: flow, value: value)
            activeSignIn = nil
            connectors = try await service.connectors()
            attachAfterConnect = name
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    public func saveConnectorClient(name: String, id: String, secret: String?) async -> Bool {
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

    public func signOutConnector(name: String, account: String) async {
        guard let service else { return }
        do {
            try await service.connectorSignout(name: name, account: account)
            connectors = try await service.connectors()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    internal func beginFlowPoll(flow: String, name: String) {
        flowPoll?.cancel()
        flowPoll = Task { [weak self] in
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
            await loadConnectors()
            if !target.isEmpty { attachAfterConnect = target }
            return true
        }
        if state.state == "failed" || state.state == "expired" {
            problem = state.why ?? "Sign-in did not finish."
            activeSignIn = nil
            return true
        }
        if pollOnWaiting {
            beginFlowPoll(flow: flow, name: target)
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
