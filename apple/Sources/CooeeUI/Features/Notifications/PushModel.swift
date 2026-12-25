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
    @ObservationIgnored private var catchingUp: Task<Void, Never>?
    @ObservationIgnored private var left: [LeftServer] = []
    @ObservationIgnored private var unsentTokens: [String?: String] = [:]
    @ObservationIgnored private var endedActivities: Set<String> = []
    /// Told when the server changes: the app ends the Live Activities of the one it left and returns their ids.
    @ObservationIgnored public var onMoved: (() -> [String])?
    /// Asks the system for permission; the app sets it.
    @ObservationIgnored public var onRequest: (() async -> Void)?
    @ObservationIgnored public var onEnabledChange: ((Bool) -> Void)?

    internal init(service: PushService?) {
        self.service = service
    }

    /// Moves this device's notifications off the server being left and on to `next`, which has never seen its tokens.
    internal func move(to next: PushService?) {
        let before = moving
        let wanted = enabled
        if let service, service !== next { left.append(LeftServer(service: service, apnsToken: apnsToken)) }
        service = next
        endpoints = []
        unsentTokens = [:]
        endedActivities.formUnion(onMoved?() ?? [])
        moving = Task {
            await before?.value
            guard let next, service === next else { return }
            if wanted, let token = apnsToken { await register(token: token) }
            if let token = activityToken { await registerActivity(token: token, activity: nil) }
        }
        catchUp()
    }

    /// Tries again what a server didn't hear: a token it needs, or that this device has left it.
    internal func catchUp() {
        guard catchingUp == nil, !left.isEmpty || !unsentTokens.isEmpty else { return }
        catchingUp = Task {
            await moving?.value
            for (activity, token) in unsentTokens { await registerActivity(token: token, activity: activity) }
            for server in left where await server.forgetsThisDevice() { left.removeAll { $0.id == server.id } }
            catchingUp = nil
        }
    }

    internal func settled() async {
        await moving?.value
        await catchingUp?.value
    }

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
        if let activity, endedActivities.contains(activity) { return }
        if activity == nil { activityToken = token }
        guard let service else { return }
        do {
            _ = try await service.registerActivity(token: token, activity: activity, env: env)
            unsentTokens[activity] = nil
        } catch {
            if self.service === service { unsentTokens[activity] = token }
        }
    }

    /// Refreshes registered APNs endpoints for this device (`GET /push/endpoints`).
    public func refresh() async {
        await moving?.value
        guard let service else { return }
        if let registered = try? await service.pushEndpoints(), self.service === service {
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

/// A server this device left, until it has forgotten the device's tokens.
private struct LeftServer: Identifiable {
    let id = UUID()
    let service: PushService
    let apnsToken: String?

    @MainActor func forgetsThisDevice() async -> Bool {
        do {
            if let apnsToken { _ = try await service.unregisterApns(token: apnsToken, env: PushModel.defaultEnv) }
            _ = try await service.unregisterActivity()
            return true
        } catch FfiError.Http(let status, _) {
            return status < 500
        } catch {
            return false
        }
    }
}
