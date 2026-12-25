import CooeeFFI
import Foundation
import Observation

/// This device's notifications: whether they are on, where they go, and what the last call said.
@MainActor @Observable
public final class PushModel {
    public var enabled = true
    public private(set) var endpoints: [String] = []
    public var status: String?

    @ObservationIgnored private var apnsToken: String?
    @ObservationIgnored private var activityToken: String?
    @ObservationIgnored internal private(set) var service: PushService?
    @ObservationIgnored private var moving: Task<Void, Never>?
    /// Told when the server changes: the app ends the Live Activity of the one it left.
    @ObservationIgnored public var onMoved: (() -> Void)?
    /// Asks the system for permission; the app sets it.
    @ObservationIgnored public var onRequest: (() async -> Void)?
    @ObservationIgnored public var onEnabledChange: ((Bool) -> Void)?

    internal init(service: PushService?) {
        self.service = service
    }

    /// Moves this device's notifications off the server being left and on to `next`, which has never seen its tokens.
    internal func move(to next: PushService?) {
        let left = service
        let before = moving
        service = next
        endpoints = []
        onMoved?()
        moving = Task {
            await before?.value
            if let left, let token = apnsToken { _ = try? await left.unregisterApns(token: token, env: Self.defaultEnv) }
            guard next != nil else { return }
            if enabled, let token = apnsToken { await register(token: token) }
            if let token = activityToken { await registerActivity(token: token, activity: nil) }
        }
    }

    internal func settled() async { await moving?.value }

    /// Registers this device's APNs hex token with the hub (`POST /push/apns`).
    public func register(token: String, env: ApnsEnvironment? = PushModel.defaultEnv) async {
        apnsToken = token
        guard let service else { return }
        do {
            status = try await service.registerApns(token: token, env: env)
            endpoints = (try? await service.pushEndpoints()) ?? endpoints
            enabled = true
            onEnabledChange?(true)
        } catch {
            status = error.localizedDescription
        }
    }

    /// Unregisters this device's APNs token from the hub (`DELETE /push/apns`).
    public func unregister(env: ApnsEnvironment? = PushModel.defaultEnv) async {
        guard let service, let token = apnsToken else {
            enabled = false
            onEnabledChange?(false)
            return
        }
        do {
            status = try await service.unregisterApns(token: token, env: env)
            endpoints = (try? await service.pushEndpoints()) ?? []
            apnsToken = nil
            enabled = false
            onEnabledChange?(false)
        } catch {
            status = error.localizedDescription
        }
    }

    /// Registers an ActivityKit push-to-start (`activity == nil`) or per-activity update token.
    public func registerActivity(
        token: String, activity: String?, env: ApnsEnvironment? = PushModel.defaultEnv
    ) async {
        if activity == nil { activityToken = token }
        guard let service else { return }
        _ = try? await service.registerActivity(token: token, activity: activity, env: env)
    }

    /// Refreshes registered APNs endpoints for this device (`GET /push/endpoints`).
    public func refresh() async {
        guard let service else { return }
        if let registered = try? await service.pushEndpoints() {
            endpoints = registered
            enabled = !registered.isEmpty
        }
    }

    /// Sends a test push alert to this device (`POST /push/test`).
    public func sendTest() async {
        guard let service else { return }
        do {
            status = try await service.pushTest()
        } catch {
            status = error.localizedDescription
        }
    }

    public static var defaultEnv: ApnsEnvironment {
        #if DEBUG
            return .sandbox
        #else
            return .production
        #endif
    }
}
