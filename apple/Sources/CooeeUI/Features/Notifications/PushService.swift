import CooeeFFI

/// Where this device's notifications are sent.
public protocol PushService: ChatService {
    func registerApns(token: String, env: ApnsEnvironment?) async throws -> String
    func unregisterApns(token: String, env: ApnsEnvironment?) async throws -> String
    func registerActivity(token: String, activity: String?, env: ApnsEnvironment?) async throws -> String
    /// Forgets every Live Activity token of this device.
    func unregisterActivity() async throws -> String
    func pushEndpoints() async throws -> [String]
    func pushTest() async throws -> String
}

extension CooeeClient: PushService {}
