import CooeeFFI
import Foundation

/// Paired devices, pairing requests and passkeys.
public protocol DeviceService: ChatService {
    func devices() async throws -> [DeviceInfo]
    func renameDevice(id: String, label: String) async throws -> String
    func removeDevice(id: String) async throws
    func pairAsks() async throws -> [PairAskInfo]
    func pairAnswer(id: String, yes: Bool, passkey: Assertion?) async throws
    func openPairCode() async throws -> PairCodeInfo
    func passkeys() async throws -> [PasskeyInfo]
    func removePasskey(id: String) async throws
    func passkeySignin(assertion: Assertion) async throws -> String
}

extension CooeeClient: DeviceService {}
