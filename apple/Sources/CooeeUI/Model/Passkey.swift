// Device passkey signing (WebAuthn ES256) for Face ID card approvals, ported from the legacy `Passkey.swift`
// and `DeviceKey+Live.swift`: registers this device's Keychain / Secure Enclave P-256 key once per server and
// signs each fresh challenge from `POST /passkey/challenge`.
import CooeeFFI
import CryptoKit
import Foundation
import Security

/// Failures while proving the owner's identity with a device passkey.
public enum PasskeyError: LocalizedError, Sendable {
    case noKey
    case notConfirmed
    case noServer

    public var errorDescription: String? {
        switch self {
        case .noKey: "This device can't keep a key to approve with."
        case .notConfirmed: "Not approved: it wasn't confirmed it's you."
        case .noServer: "Not connected to a server."
        }
    }
}

/// A P-256 key that proves this device is the owner: its uncompressed X9.63 public point and a DER ECDSA signer.
public struct DeviceKey: Sendable {
    private static let spkiHeader = Data([
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
        0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ])

    public let point: Data
    /// Whether `sign(_:)` itself enforces owner presence (`.userPresence` Keychain/Secure Enclave key).
    /// When `false` (macOS ad-hoc fallback key), `Passkey.prove` prompts via `Owner.confirm` once before signing.
    public let verifiesPresence: Bool
    private let signer: @Sendable (Data) throws -> Data

    public var id: String { Data(SHA256.hash(data: point)).base64URL }
    internal var spkiKey: String { (Self.spkiHeader + point).base64URL }

    public init(
        point: Data,
        verifiesPresence: Bool = true,
        sign: @escaping @Sendable (Data) throws -> Data
    ) {
        self.point = point
        self.verifiesPresence = verifiesPresence
        signer = sign
    }

    public func sign(_ message: Data) throws -> Data { try signer(message) }
}

/// Keeps one Face ID / passcode-protected P-256 key per server in the Secure Enclave or Data Protection Keychain,
/// falling back on macOS ad-hoc builds lacking Data Protection Keychain entitlements to the legacy login keychain.
public struct DeviceKeychain: Sendable {
    private let tag: Data

    public init(server: URL) {
        tag = Data("dev.cooee.device.\(server.absoluteString)".utf8)
    }

    public func key() throws -> DeviceKey {
        #if os(macOS)
            guard let (key, useDataProtection) = resolveMacKey() else { throw PasskeyError.noKey }
            return try makeDeviceKey(key, useDataProtection: useDataProtection)
        #else
            guard let key = Self.lookup(tag: tag, dataProtection: true).key
                ?? made(inEnclave: true)
                ?? made(inEnclave: false)
            else { throw PasskeyError.noKey }
            return try makeDeviceKey(key, useDataProtection: true)
        #endif
    }

    internal func delete() {
        for dataProtection in [true, false] {
            var query: [CFString: CFTypeRef] = [
                kSecClass: kSecClassKey,
                kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
                kSecAttrApplicationTag: tag as CFData,
            ]
            if dataProtection { query[kSecUseDataProtectionKeychain] = kCFBooleanTrue }
            SecItemDelete(query as CFDictionary)
        }
    }

    private func makeDeviceKey(_ key: SecKey, useDataProtection: Bool) throws -> DeviceKey {
        guard let point = SecKeyCopyPublicKey(key).flatMap({ SecKeyCopyExternalRepresentation($0, nil) })
        else { throw PasskeyError.noKey }
        let tag = self.tag
        return DeviceKey(point: point as Data, verifiesPresence: useDataProtection) { message in
            guard let signing = Self.lookup(tag: tag, dataProtection: useDataProtection).key,
                let sig = SecKeyCreateSignature(signing, .ecdsaSignatureMessageX962SHA256, message as CFData, nil)
            else {
                throw PasskeyError.notConfirmed
            }
            return sig as Data
        }
    }

    #if os(macOS)
        private func resolveMacKey() -> (SecKey, Bool)? {
            let dp = Self.lookup(tag: tag, dataProtection: true)
            if let found = dp.key { return (found, true) }
            if dp.status != errSecMissingEntitlement,
                let created = made(inEnclave: true) ?? made(inEnclave: false)
            {
                return (created, true)
            }
            // Ad-hoc / unsigned macOS builds fail Data Protection Keychain with errSecMissingEntitlement (-34018);
            // store a permanent P-256 key in the login keychain and let `Passkey.prove` gate signing via `Owner.confirm`.
            if let legacy = Self.lookup(tag: tag, dataProtection: false).key ?? madeLegacy() {
                return (legacy, false)
            }
            return nil
        }

        private func madeLegacy() -> SecKey? {
            let own: [CFString: CFTypeRef] = [
                kSecAttrIsPermanent: kCFBooleanTrue,
                kSecAttrApplicationTag: tag as CFData,
            ]
            let attributes: [CFString: CFTypeRef] = [
                kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
                kSecAttrKeySizeInBits: 256 as CFNumber,
                kSecPrivateKeyAttrs: own as CFDictionary,
            ]
            return SecKeyCreateRandomKey(attributes as CFDictionary, nil)
        }
    #endif

    private static func lookup(tag: Data, dataProtection: Bool) -> (key: SecKey?, status: OSStatus) {
        var query: [CFString: CFTypeRef] = [
            kSecClass: kSecClassKey,
            kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrApplicationTag: tag as CFData,
            kSecReturnRef: kCFBooleanTrue,
        ]
        if dataProtection { query[kSecUseDataProtectionKeychain] = kCFBooleanTrue }
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        guard status == errSecSuccess, let found, CFGetTypeID(found) == SecKeyGetTypeID() else {
            return (nil, status)
        }
        return (unsafeDowncast(found, to: SecKey.self), status)
    }

    private func made(inEnclave: Bool) -> SecKey? {
        let flags: SecAccessControlCreateFlags = inEnclave ? [.privateKeyUsage, .userPresence] : .userPresence
        let when = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        guard let access = SecAccessControlCreateWithFlags(nil, when, flags, nil) else { return nil }
        let own: [CFString: CFTypeRef] = [
            kSecAttrIsPermanent: kCFBooleanTrue,
            kSecAttrApplicationTag: tag as CFData,
            kSecAttrAccessControl: access,
        ]
        var attributes: [CFString: CFTypeRef] = [
            kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits: 256 as CFNumber,
            kSecUseDataProtectionKeychain: kCFBooleanTrue,
            kSecPrivateKeyAttrs: own as CFDictionary,
        ]
        if inEnclave { attributes[kSecAttrTokenID] = kSecAttrTokenIDSecureEnclave }
        return SecKeyCreateRandomKey(attributes as CFDictionary, nil)
    }
}

/// WebAuthn ES256 passkey ceremony over `ChatService`.
public enum Passkey {
    private static func ceremony(_ kind: String, challenge: String, base: URL) throws -> (client: Data, auth: Data) {
        let parts = URLComponents(url: base, resolvingAgainstBaseURL: true)
        let host = parts?.host ?? ""
        let scheme = parts?.scheme ?? "https"
        let defaultPort = (scheme == "https" && parts?.port == 443) || (scheme == "http" && parts?.port == 80)
        let hostPart = host.contains(":") && !host.hasPrefix("[") ? "[\(host)]" : host
        let portPart = defaultPort ? "" : (parts?.port.map { ":\($0)" } ?? "")
        let origin = "\(scheme)://\(hostPart)\(portPart)"
        let encoder = JSONEncoder()
        encoder.outputFormatting = .withoutEscapingSlashes
        let client = try encoder.encode(["type": kind, "challenge": challenge, "origin": origin])
        let auth = Data(SHA256.hash(data: Data(host.utf8))) + [0x05, 0, 0, 0, 0]
        return (client, auth)
    }

    internal static func registration(key: DeviceKey, challenge: String, base: URL) throws -> NewPasskey {
        let (client, auth) = try ceremony("webauthn.create", challenge: challenge, base: base)
        return NewPasskey(id: key.id, key: key.spkiKey, client: client.base64URL, auth: auth.base64URL)
    }

    internal static func assertion(key: DeviceKey, challenge: String, base: URL) throws -> Assertion {
        let (client, auth) = try ceremony("webauthn.get", challenge: challenge, base: base)
        let sig = try key.sign(auth + Data(SHA256.hash(data: client)))
        return Assertion(id: key.id, client: client.base64URL, auth: auth.base64URL, sig: sig.base64URL)
    }

    /// Registers `deviceKey`'s public key with `service` if not yet known (without signing a challenge).
    public static func register(
        using deviceKey: @Sendable (URL) throws -> DeviceKey,
        on service: ChatService
    ) async throws {
        guard let base = service.serverURL else { throw PasskeyError.noServer }
        let key = try deviceKey(base)
        let asked = try await service.passkeyChallenge()
        if !asked.ids.contains(key.id) {
            try await service.registerPasskey(
                passkey: try registration(key: key, challenge: asked.challenge, base: base))
        }
    }

    /// Registers `deviceKey`'s public key with `service` if not yet known, then signs a fresh challenge.
    /// When `key.verifiesPresence` is `false` (macOS ad-hoc fallback), calls `confirm(reason)` once before signing.
    public static func prove(
        using deviceKey: @Sendable (URL) throws -> DeviceKey,
        on service: ChatService,
        reason: String = "Confirm with your passkey",
        confirm: @Sendable (String) async -> Bool = Owner.confirm
    ) async throws -> Assertion {
        guard let base = service.serverURL else { throw PasskeyError.noServer }
        let key = try deviceKey(base)
        if !key.verifiesPresence {
            guard await confirm(reason) else { throw PasskeyError.notConfirmed }
        }
        var asked = try await service.passkeyChallenge()
        if !asked.ids.contains(key.id) {
            try await service.registerPasskey(
                passkey: try registration(key: key, challenge: asked.challenge, base: base))
            asked = try await service.passkeyChallenge()
        }
        return try assertion(key: key, challenge: asked.challenge, base: base)
    }
}

extension Data {
    internal var base64URL: String {
        base64EncodedString().replacing("+", with: "-").replacing("/", with: "_").replacing("=", with: "")
    }
}
