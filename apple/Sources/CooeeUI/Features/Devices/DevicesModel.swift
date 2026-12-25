import CooeeFFI
import Foundation
import Observation

/// Paired devices, requests to pair (approved with Face ID) and passkeys.
@MainActor @Observable
public final class DevicesModel {
    public private(set) var rows: [DeviceInfo] = []
    public private(set) var pairAsks: [PairAskInfo] = []
    public var pairCode: PairCodeInfo?
    public private(set) var passkeys: [PasskeyInfo] = []
    public private(set) var busy = false
    public private(set) var problem: String?

    @ObservationIgnored private let service: DeviceService?
    @ObservationIgnored private let deviceKey: @Sendable (URL) throws -> DeviceKey
    @ObservationIgnored private let ownerConfirm: @Sendable (String) async -> Bool

    public init(
        service: DeviceService?,
        deviceKey: @escaping @Sendable (URL) throws -> DeviceKey = { try DeviceKeychain(server: $0).key() },
        ownerConfirm: @escaping @Sendable (String) async -> Bool = Owner.confirm
    ) {
        self.service = service
        self.deviceKey = deviceKey
        self.ownerConfirm = ownerConfirm
    }

    public func load() async {
        guard let service else { return }
        do {
            async let d = service.devices()
            async let a = service.pairAsks()
            async let p = service.passkeys()
            let (dev, asks, keys) = try await (d, a, p)
            rows = dev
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
            await load()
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
            if let idx = rows.firstIndex(where: { $0.id == device.id }) { rows[idx].label = saved }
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
            rows.removeAll { $0.id == device.id }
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
