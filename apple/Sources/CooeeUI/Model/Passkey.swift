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
    private let signer: @Sendable (Data) throws -> Data

    public var id: String { Data(SHA256.hash(data: point)).base64URL }
    internal var spkiKey: String { (Self.spkiHeader + point).base64URL }

    public init(point: Data, sign: @escaping @Sendable (Data) throws -> Data) {
        self.point = point
        signer = sign
    }

    public func sign(_ message: Data) throws -> Data { try signer(message) }
}

/// Keeps one Face ID / passcode-protected P-256 key per server in the Secure Enclave or Data Protection Keychain.
public struct DeviceKeychain: Sendable {
    private let tag: Data

    private var query: [CFString: CFTypeRef] {
        [
            kSecClass: kSecClassKey,
            kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrApplicationTag: tag as CFData,
            kSecUseDataProtectionKeychain: kCFBooleanTrue,
            kSecReturnRef: kCFBooleanTrue,
        ]
    }

    public init(server: URL) {
        tag = Data("dev.cooee.device.\(server.absoluteString)".utf8)
    }

    public func key() throws -> DeviceKey {
        guard let key = stored() ?? made(inEnclave: true) ?? made(inEnclave: false),
            let point = SecKeyCopyPublicKey(key).flatMap({ SecKeyCopyExternalRepresentation($0, nil) })
        else { throw PasskeyError.noKey }
        let tag = self.tag
        return DeviceKey(point: point as Data) { message in
            guard let signing = Self.lookup(tag: tag),
                let sig = SecKeyCreateSignature(signing, .ecdsaSignatureMessageX962SHA256, message as CFData, nil)
            else {
                throw PasskeyError.notConfirmed
            }
            return sig as Data
        }
    }

    private func stored() -> SecKey? { Self.lookup(tag: tag) }

    private static func lookup(tag: Data) -> SecKey? {
        let query: [CFString: CFTypeRef] = [
            kSecClass: kSecClassKey,
            kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrApplicationTag: tag as CFData,
            kSecUseDataProtectionKeychain: kCFBooleanTrue,
            kSecReturnRef: kCFBooleanTrue,
        ]
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let found,
            CFGetTypeID(found) == SecKeyGetTypeID()
        else { return nil }
        return unsafeDowncast(found, to: SecKey.self)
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

    /// Registers `deviceKey`'s public key with `service` if not yet known, then signs a fresh challenge.
    public static func prove(
        using deviceKey: @Sendable (URL) throws -> DeviceKey,
        on service: ChatService
    ) async throws -> Assertion {
        guard let base = service.serverURL else { throw PasskeyError.noServer }
        let key = try deviceKey(base)
        var asked = try await service.passkeyChallenge()
        if !asked.ids.contains(key.id) {
            try await service.registerPasskey(passkey: try registration(key: key, challenge: asked.challenge, base: base))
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
