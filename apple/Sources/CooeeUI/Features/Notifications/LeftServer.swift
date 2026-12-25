// A server this device left, until it has forgotten where to send notifications.
import CooeeFFI
import Foundation

@MainActor
internal final class LeftServer {
    private let service: PushService
    private let settling: Task<Void, Never>?
    private var token: String?
    private var alertsOff = false
    private var activitiesOff = false
    private var trying: Task<Void, Never>?

    /// `settling` is the registration still under way there, which would undo a goodbye sent before it ends.
    internal init(service: PushService, settling: Task<Void, Never>?) {
        self.service = service
        self.settling = settling
    }

    internal var knowsThisDevice: Bool { !alertsOff || !activitiesOff }

    /// Tells it to forget this device, whose alert token is `token` once the system has given it.
    internal func leave(token: String?) {
        self.token = token ?? self.token
        guard trying == nil, knowsThisDevice, !activitiesOff || self.token != nil else { return }
        trying = Task {
            await settling?.value
            if !activitiesOff { activitiesOff = await done { _ = try await service.unregisterActivity() } }
            if !alertsOff, let token = self.token {
                alertsOff = await done { _ = try await service.unregisterApns(token: token, env: PushModel.defaultEnv) }
            }
            trying = nil
        }
    }

    internal func tried() async { await trying?.value }

    private func done(_ call: () async throws -> Void) async -> Bool {
        do {
            try await call()
            return true
        } catch FfiError.Http(let status, _) {
            return status < 500 && status != 408 && status != 429
        } catch {
            return false
        }
    }
}
