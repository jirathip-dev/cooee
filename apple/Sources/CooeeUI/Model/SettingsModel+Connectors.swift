// Connectors operations on `SettingsModel`: catalogue add/remove, OAuth/token/owner-client sign-in, flow polling.
import CooeeFFI
import Foundation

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

    public func addConnector(_ name: String) async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.addConnector(catalogue: name)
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
        let origin = service.serverURL?.absoluteString ?? "https://localhost"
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
                guard let self, let service = self.service else { return }
                if let state = try? await service.connectorFlow(flow: flow) {
                    self.flowState = state
                    if state.state == "signed_in" {
                        self.activeSignIn = nil
                        await self.loadConnectors()
                        self.attachAfterConnect = name
                        return
                    }
                    if state.state == "failed" || state.state == "expired" {
                        self.problem = state.why ?? "Sign-in did not finish."
                        self.activeSignIn = nil
                        return
                    }
                }
            }
        }
    }
}
