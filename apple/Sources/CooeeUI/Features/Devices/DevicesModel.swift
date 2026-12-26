import CooeeFFI
import Foundation
import Observation

/// Paired devices, requests to pair (approved with Face ID) and passkeys.
@MainActor @Observable
public final class DevicesModel {
    public private(set) var rows: [DeviceInfo] = []
    public private(set) var pairAsks: [PairAskInfo] = []
    private(set) var reading = Reading()
    /// The code shown to pair another device. It works once, for ten minutes.
    public private(set) var pairCode: PairCodeInfo?
    public private(set) var passkeys: [PasskeyInfo] = []
    public private(set) var busy = false
    public private(set) var problem: String?
    /// Why no code to pair with could be shown.
    public private(set) var codeProblem: String?
    /// Whether the owner waits for a code. Until it comes, no other can be asked for.
    private(set) var awaitsCode = false

    /// Counts the codes asked for or put away, so only the answer to the last of these shows.
    @ObservationIgnored private var codeTurn = 0
    /// The last request for a code, which may still run after the owner left the page.
    @ObservationIgnored private var codeRequest: Task<Void, Never>?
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

    /// Whether there is a server to let another device in to.
    var isPaired: Bool { service != nil }

    public func load() async {
        guard let service else { return }
        let asked = reading.ask()
        do {
            async let d = service.devices()
            async let a = service.pairAsks()
            async let p = service.passkeys()
            let (dev, asks, keys) = try await (d, a, p)
            guard reading.answered(asked) else { return }
            rows = dev
            pairAsks = asks
            passkeys = keys
            problem = nil
        } catch {
            reading.failed(error, asked)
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

    /// Asks for a code to show, and takes the last one off the page: it stops working once the server makes another,
    /// even if the answer never comes. The server keeps only the last code it made, so requests go out one at a time:
    /// two at once could be served in either order, and the code shown could be the one that no longer works.
    public func openPairCode() async {
        guard let service, !awaitsCode else { return }
        awaitsCode = true
        (pairCode, codeProblem) = (nil, nil)
        codeTurn += 1
        let (mine, before) = (codeTurn, codeRequest)
        let request = Task {
            await before?.value
            guard mine == codeTurn else { return }
            let answer: Result<PairCodeInfo, Error>
            do { answer = .success(try await service.openPairCode()) } catch { answer = .failure(error) }
            guard mine == codeTurn else { return }
            awaitsCode = false
            switch answer {
            case .success(let code): pairCode = code
            case .failure(let error): codeProblem = error.localizedDescription
            }
        }
        codeRequest = request
        await request.value
    }

    /// Takes the code off the page, for good: by the next visit it may be used or too old.
    func closePairCode() {
        codeTurn += 1
        awaitsCode = false
        pairCode = nil
        codeProblem = nil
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
