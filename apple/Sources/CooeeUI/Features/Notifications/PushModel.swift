import CooeeFFI
import Foundation
import Observation

/// This device's notifications: whether they are on, where they go, and what the last call said.
@MainActor @Observable
public final class PushModel {
    public var enabled = true
    public private(set) var endpoints: [String] = []
    public var status: String?
    private(set) var reading = Reading()
    /// Whether the owner turned notifications off here.
    private(set) var turnedOff = false
    private(set) var service: PushService?

    @ObservationIgnored private var apnsToken: String?
    @ObservationIgnored private var activityToken: String?
    @ObservationIgnored private var moving: Task<Void, Never>?
    @ObservationIgnored private var catchingUp: Task<Void, Never>?
    @ObservationIgnored private var left: [LeftServer] = []
    @ObservationIgnored private var alertsUnsent = false
    @ObservationIgnored private var startUnsent = false
    @ObservationIgnored private var update: (activity: String, token: String, unsent: Bool)?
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
        let wanted = (enabled || alertsUnsent) && !turnedOff
        before?.cancel()
        if let service, service !== next { left.append(LeftServer(service: service, settling: before)) }
        service = next
        endpoints = []
        reading = Reading()
        (alertsUnsent, startUnsent, update) = (false, false, nil)
        endedActivities.formUnion(onMoved?() ?? [])
        moving = Task {
            guard let next, service === next else { return }
            if wanted, let token = apnsToken { await register(token: token) }
            if service === next, let token = activityToken { await registerActivity(token: token, activity: nil) }
        }
        catchUp()
    }

    /// Tries again what a server didn't hear: a token it needs, or that this device has left it.
    public func catchUp() {
        left.removeAll { !$0.knowsThisDevice }
        for server in left { server.leave(token: apnsToken) }
        guard catchingUp == nil, alertsUnsent || startUnsent || update?.unsent == true else { return }
        catchingUp = Task {
            await moving?.value
            if alertsUnsent, let token = apnsToken {
                if turnedOff { await unregister() } else { await register(token: token) }
            }
            if startUnsent, let token = activityToken { await registerActivity(token: token, activity: nil) }
            if let update, update.unsent { await registerActivity(token: update.token, activity: update.activity) }
            catchingUp = nil
        }
    }

    internal func settled() async {
        await moving?.value
        await catchingUp?.value
        for server in left { await server.tried() }
    }

    /// Takes up the choice saved when the app last ran.
    public func restore(off: Bool) {
        turnedOff = off
        enabled = !off
    }

    /// Turns notifications on, asking the system first; its token registers this device.
    internal func turnOn() async {
        (turnedOff, alertsUnsent, enabled) = (false, false, true)
        await onRequest?()
    }

    /// The system gave this device its alert token. With notifications off, the server is told again to forget it.
    public func arrived(token: String) async {
        guard turnedOff else { return await register(token: token) }
        apnsToken = token
        for server in left { server.leave(token: token) }
        await unregister()
    }

    /// Registers this device's APNs hex token with the hub (`POST /push/apns`).
    public func register(token: String, env: ApnsEnvironment? = PushModel.defaultEnv) async {
        apnsToken = token
        turnedOff = false
        for server in left { server.leave(token: token) }
        guard let service else { return }
        do {
            let said = try await service.registerApns(token: token, env: env)
            await reread(service, otherwise: [token])
            guard self.service === service else { return }
            alertsUnsent = false
            if turnedOff { return await unregister(env: env) }
            status = said
            enabled = true
            onEnabledChange?(true)
        } catch {
            guard self.service === service else { return }
            status = error.localizedDescription
            alertsUnsent = true
        }
    }

    /// Unregisters this device's APNs token from the hub (`DELETE /push/apns`); the choice holds even when the hub can't be told yet.
    public func unregister(env: ApnsEnvironment? = PushModel.defaultEnv) async {
        turnedOff = true
        enabled = false
        onEnabledChange?(false)
        guard let service else { return }
        guard let token = apnsToken else { return alertsUnsent = true }
        do {
            let said = try await service.unregisterApns(token: token, env: env)
            await reread(service, otherwise: [])
            guard self.service === service else { return }
            alertsUnsent = !turnedOff
            if alertsUnsent { return }
            status = said
        } catch {
            guard self.service === service else { return }
            status = error.localizedDescription
            alertsUnsent = true
        }
    }

    /// Registers an ActivityKit push-to-start (`activity == nil`) or per-activity update token.
    public func registerActivity(
        token: String, activity: String?, env: ApnsEnvironment? = PushModel.defaultEnv
    ) async {
        if let activity {
            if endedActivities.contains(activity) { return }
            update = (activity, token, false)
        } else {
            activityToken = token
        }
        guard let service else { return }
        let sent = (try? await service.registerActivity(token: token, activity: activity, env: env)) != nil
        guard self.service === service else { return }
        if activity == nil {
            startUnsent = !sent
        } else if update?.token == token {
            update?.unsent = !sent
        }
    }

    /// Refreshes registered APNs endpoints for this device (`GET /push/endpoints`).
    public func refresh() async {
        await moving?.value
        guard let service else { return }
        let asked = reading.ask()
        do {
            let registered = try await service.pushEndpoints()
            guard self.service === service, reading.answered(asked) else { return }
            endpoints = registered
            if !alertsUnsent, !turnedOff { enabled = !registered.isEmpty }
        } catch {
            if self.service === service { reading.failed(error, asked) }
        }
    }

    /// Reads the endpoints after `service` took a change to them. When it can't say, they are `changed`.
    private func reread(_ service: PushService, otherwise changed: [String]) async {
        guard self.service === service else { return }
        reading.changed()
        let asked = reading.ask()
        let registered = try? await service.pushEndpoints()
        if self.service === service, reading.answered(asked) { endpoints = registered ?? changed }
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
