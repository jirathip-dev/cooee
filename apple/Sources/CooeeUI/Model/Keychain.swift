// Paired server credentials in the Apple Keychain (ported from legacy `CooeeAPI/Keychain.swift`):
// stores `{ url, token }` JSON as a generic password (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`)
// so the pairing token is never written to plain UserDefaults.
import Foundation
import Security

/// A paired server's address and device token, wire-compatible with legacy `CooeeCore.Server` JSON.
public struct StoredServer: Codable, Equatable, Sendable {
    public let url: String
    public let token: String

    public init(url: String, token: String) {
        self.url = url
        self.token = token
    }
}

/// Persistent storage for paired server credentials (Keychain in production, in-memory in tests).
public protocol CredentialStore: Sendable {
    func load() -> StoredServer?
    func save(_ server: StoredServer)
    func clear()
}

/// Stores the paired server URL and token in the Apple Keychain.
public struct ServerKeychain: CredentialStore, Sendable {
    #if os(iOS)
        public static let sharedGroup: String? = GlanceCache.group
    #else
        public static let sharedGroup: String? = nil
    #endif

    private let service: String
    private let account: String
    private let group: String?

    private var baseQuery: [CFString: CFTypeRef] {
        [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service as CFString,
            kSecAttrAccount: account as CFString,
        ]
    }

    public init(service: String = "dev.cooee.app", account: String = "server", group: String? = ServerKeychain.sharedGroup) {
        self.service = service
        self.account = account
        self.group = group
    }

    public func load() -> StoredServer? {
        if let group, let grouped = find(withGroup: group) {
            return grouped
        }
        guard let server = find(withGroup: nil) else { return nil }
        if group != nil { save(server) }
        return server
    }

    public func save(_ server: StoredServer) {
        clear()
        guard let data = try? JSONEncoder().encode(server) else { return }
        var item = baseQuery
        item[kSecValueData] = data as CFData
        item[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        if let group { item[kSecAttrAccessGroup] = group as CFString }
        _ = SecItemAdd(item as CFDictionary, nil)
    }

    public func clear() {
        SecItemDelete(baseQuery as CFDictionary)
        if let group {
            var grouped = baseQuery
            grouped[kSecAttrAccessGroup] = group as CFString
            SecItemDelete(grouped as CFDictionary)
        }
    }

    private func find(withGroup accessGroup: String?) -> StoredServer? {
        var query = baseQuery
        if let accessGroup { query[kSecAttrAccessGroup] = accessGroup as CFString }
        query[kSecReturnData] = kCFBooleanTrue
        query[kSecMatchLimit] = kSecMatchLimitOne
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data else {
            return nil
        }
        return try? JSONDecoder().decode(StoredServer.self, from: data)
    }

    /// Removes any plaintext `server` / `token` entries left in `UserDefaults` by earlier builds.
    public static func purgeLegacyDefaults(_ defaults: UserDefaults = .standard) {
        defaults.removeObject(forKey: "server")
        defaults.removeObject(forKey: "token")
    }
}
