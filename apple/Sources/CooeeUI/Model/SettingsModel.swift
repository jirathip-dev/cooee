// Settings v2 state (`@Observable`): Sign-ins (with inline shed CLI login polling), Devices (with Face ID passkey
// pairing approvals, QR pair code, and Passkeys); Connectors methods live in `SettingsModel+Connectors.swift`.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class SettingsModel {
    // Sign-ins
    public var signins: [SignInRow] = []
    public var checkingLogins = false
    public var activeLoginProvider: String?
    public var loginScreen: LoginScreen?

    // Devices & Passkeys
    public var devices: [DeviceInfo] = []
    public var pairAsks: [PairAskInfo] = []
    public var pairCode: PairCodeInfo?
    public var passkeys: [PasskeyInfo] = []

    // Connectors
    public var connectors = ConnectorsData(catalogue: [], connectors: [])
    public var activeSignIn: (name: String, info: ConnectorSignInInfo)?
    public var flowState: ConnectorFlowInfo?
    public var attachAfterConnect: String?

    public var busy = false
    public var problem: String?

    @ObservationIgnored internal let service: PanelService?
    @ObservationIgnored private let deviceKey: @Sendable (URL) throws -> DeviceKey
    @ObservationIgnored private let ownerConfirm: @Sendable (String) async -> Bool
    @ObservationIgnored private var loginPoll: Task<Void, Never>?
    @ObservationIgnored internal var flowPoll: Task<Void, Never>?

    public init(
        service: PanelService?,
        deviceKey: @escaping @Sendable (URL) throws -> DeviceKey = { try DeviceKeychain(server: $0).key() },
        ownerConfirm: @escaping @Sendable (String) async -> Bool = Owner.confirm
    ) {
        self.service = service
        self.deviceKey = deviceKey
        self.ownerConfirm = ownerConfirm
    }

    /// Number of connected servers that currently have an account needing sign-in (amber badge in Settings menu).
    public var needsSignInCount: Int {
        connectors.connectors.filter { c in
            c.accounts.isEmpty || c.accounts.contains { $0.state != "signed_in" }
        }.count
    }

    /// Pending pairing requests waiting for Face ID approval.
    public var pendingApprovalsCount: Int { pairAsks.count }

    public func loadAll() async {
        await withTaskGroup(of: Void.self) { group in
            group.addTask { await self.loadSignIns() }
            group.addTask { await self.loadDevices() }
            group.addTask { await self.loadConnectors() }
        }
    }

    public func stopPolling() {
        loginPoll?.cancel()
        loginPoll = nil
        flowPoll?.cancel()
        flowPoll = nil
    }

    // MARK: - Sign-ins

    public func loadSignIns() async {
        guard let service else { return }
        do {
            signins = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func checkLogins() async {
        guard let service else { return }
        checkingLogins = true
        defer { checkingLogins = false }
        do {
            try await service.checkLogins()
            signins = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func startLogin(provider: String, account: String?, addNew: Bool) async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            try await service.loginStart(provider: provider, account: account, addNew: addNew)
            activeLoginProvider = provider
            loginScreen = try await service.loginView(provider: provider)
            problem = nil
            beginLoginPoll(provider: provider)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func sendLoginCode(_ text: String) async {
        guard let service, let provider = activeLoginProvider else { return }
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        do {
            try await service.loginSend(provider: provider, text: trimmed)
            loginScreen = try await service.loginView(provider: provider)
            signins = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func cancelLogin() async {
        loginPoll?.cancel()
        loginPoll = nil
        let provider = activeLoginProvider
        activeLoginProvider = nil
        loginScreen = nil
        guard let service, let provider else { return }
        try? await service.loginCancel(provider: provider)
    }

    public func signOut(provider: String, account: String) async {
        guard let service else { return }
        do {
            try await service.loginSignout(provider: provider, account: account)
            signins = try await service.signins()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    private func beginLoginPoll(provider: String) {
        loginPoll?.cancel()
        loginPoll = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(900))
                guard let self, let service = self.service, self.activeLoginProvider == provider else { return }
                if let view = try? await service.loginView(provider: provider) {
                    self.loginScreen = view
                    if view.state != "running" {
                        await self.loadSignIns()
                        if view.state == "none" || view.why == "the login command finished" {
                            self.activeLoginProvider = nil
                        }
                        return
                    }
                }
            }
        }
    }

    // MARK: - Devices, Pairing Approvals & Passkeys

    public func loadDevices() async {
        guard let service else { return }
        do {
            async let d = service.devices()
            async let a = service.pairAsks()
            async let p = service.passkeys()
            let (dev, asks, keys) = try await (d, a, p)
            devices = dev
            pairAsks = asks
            passkeys = keys
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func approveAsk(_ ask: PairAskInfo) async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            let assertion: Assertion?
            if service.serverURL != nil {
                assertion = try await Passkey.prove(
                    using: deviceKey,
                    on: service,
                    reason: "Approve pairing for \(ask.label)",
                    confirm: ownerConfirm)
            } else {
                assertion = nil
            }
            try await service.pairAnswer(id: ask.id, yes: true, passkey: assertion)
            await loadDevices()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func declineAsk(_ ask: PairAskInfo) async {
        guard let service else { return }
        do {
            try await service.pairAnswer(id: ask.id, yes: false, passkey: nil)
            pairAsks.removeAll { $0.id == ask.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func renameDevice(_ device: DeviceInfo, to label: String) async {
        let trimmed = label.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let service, !trimmed.isEmpty else { return }
        do {
            let saved = try await service.renameDevice(id: device.id, label: trimmed)
            if let idx = devices.firstIndex(where: { $0.id == device.id }) { devices[idx].label = saved }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    @discardableResult
    public func removeDevice(_ device: DeviceInfo) async -> Bool {
        guard let service else { return false }
        do {
            try await service.removeDevice(id: device.id)
            devices.removeAll { $0.id == device.id }
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    public func openPairCode() async {
        guard let service else { return }
        do {
            pairCode = try await service.openPairCode()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func registerThisPasskey() async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            if service.serverURL != nil {
                guard await ownerConfirm("Register this device's passkey") else {
                    problem = PasskeyError.notConfirmed.errorDescription
                    return
                }
                try await Passkey.register(using: deviceKey, on: service)
            }
            passkeys = try await service.passkeys()
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func removePasskey(_ key: PasskeyInfo) async {
        guard let service else { return }
        do {
            try await service.removePasskey(id: key.id)
            passkeys.removeAll { $0.id == key.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
