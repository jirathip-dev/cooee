// Demo devices, pairing and passkeys.
import CooeeFFI
import Foundation

extension FixtureService: DeviceService {
    public func devices() async throws -> [DeviceInfo] { store.with { $0.devices } }

    public func renameDevice(id: String, label: String) async throws -> String {
        store.with { s in if let idx = s.devices.firstIndex(where: { $0.id == id }) { s.devices[idx].label = label }; return label }
    }

    public func removeDevice(id: String) async throws { store.with { $0.devices.removeAll { $0.id == id } } }
    public func pairAsks() async throws -> [PairAskInfo] { store.with { $0.pairAsks } }

    public func pairAnswer(id: String, yes: Bool, passkey: Assertion?) async throws {
        store.with { s in
            if let idx = s.pairAsks.firstIndex(where: { $0.id == id }) {
                let ask = s.pairAsks.remove(at: idx)
                if yes {
                    s.devices.append(DeviceInfo(
                        id: "d-\(id)", label: ask.label, created: Fixtures.ago(0), used: Fixtures.ago(0), me: false, by: ask.label))
                }
            }
        }
    }

    public func openPairCode() async throws -> PairCodeInfo {
        PairCodeInfo(code: "730518", link: "https://mac-studio.local:4747/pair?code=730518", host: "mac-studio.local:4747")
    }

    public func passkeys() async throws -> [PasskeyInfo] { store.with { $0.passkeys } }
    public func removePasskey(id: String) async throws { store.with { $0.passkeys.removeAll { $0.id == id } } }
    public func passkeySignin(assertion: Assertion) async throws -> String { "fixture-token" }
}

extension Fixtures {
    public static func sampleDevices() -> [DeviceInfo] {
        [
            DeviceInfo(id: "d-mac", label: "Mac Studio", created: ago(43200), used: ago(0), me: true, by: "Mac"),
            DeviceInfo(id: "d-phone", label: "Alex's iPhone", created: ago(14400), used: ago(12), me: false, by: "iPhone"),
        ]
    }

    public static func samplePairAsks() -> [PairAskInfo] {
        [PairAskInfo(id: "ask-1", word: "maple", label: "iPad Air", at: ago(1))]
    }

    public static func samplePasskeys() -> [PasskeyInfo] {
        [
            PasskeyInfo(id: "pk-mac", label: "Mac Studio · Touch ID", created: ago(43200), used: ago(5), mine: true),
            PasskeyInfo(id: "pk-phone", label: "Alex's iPhone · Face ID", created: ago(14400), used: ago(30), mine: false),
        ]
    }
}
