// Wave 9 extensions on `AppModel`: App Group glance cache syncing & widget reload, deep-link route handling,
// APNs & Live Activity token registration, notification action handling, alternate 3D bird app icon persistence,
// and Quick Composer / Notch Island model factories.
import CooeeFFI
import Foundation
import WidgetKit

extension AppModel {
    /// Wave 9 surface/push view of `service`, when available.
    public var surfaceService: SurfaceService? { service as? SurfaceService }

    /// Persists the chosen 3D bird icon and notifies the app target to apply it (`UIApplication` / `NSApplication`).
    public func selectAppIcon(_ choice: AppIconChoice) {
        appIcon = choice
        choice.save()
        onAppIconChange?(choice)
    }

    /// Writes the latest glance, personas, and recent threads to `glanceFolder` (the App Group container in the app)
    /// so Widgets, Live Activities, App Intents, and the Share Extension stay fresh.
    public func syncGlanceCache() async -> GlanceCache {
        let now = UInt64(Date.now.timeIntervalSince1970 * 1000)
        let snapshot: CachedSnapshot
        if let overview = try? await surfaceService?.glance() {
            snapshot = CachedSnapshot(overview)
        } else {
            snapshot = derivedSnapshot(now: now)
        }
        let personas = sessions.personas.map(CachedPersona.init)
        let threads = sessions.rows.map { row in
            CachedGlanceRow(
                thread: row.id,
                title: row.title,
                persona: row.persona,
                name: sessions.personas.first(where: { $0.id == row.persona })?.name ?? row.title,
                line: row.last,
                since: row.at ?? now
            )
        }
        let host = service?.serverURL?.host() ?? ""
        let cache = GlanceCache(glance: snapshot, personas: personas, threads: threads, host: host)
        if let glanceFolder {
            try? cache.write(GlanceCache.file(in: glanceFolder))
            WidgetCenter.shared.reloadAllTimelines()
        }
        return cache
    }

    /// Routes a deep link (`cooee://thread/<id>`, `cooee://start/<persona>`, `cooee://call/<persona>`,
    /// `cooee://connector?flow=<id>`) from Widgets, Live Activities, App Intents, Notifications, OAuth callbacks,
    /// or the Mac Notch Island.
    public func handleRoute(_ route: SurfaceRoute) async {
        if case .connector(let flow) = route {
            openSettings(.connectors)
            await settingsModel.completeConnectorFlow(flow: flow)
            return
        }
        if sessions.rows.isEmpty, service != nil {
            await refresh()
        }
        switch route {
        case .thread(let id):
            openThread(id: id)
        case .start(let personaId):
            if let persona = sessions.personas.first(where: { $0.id == personaId }) {
                newChat = persona
            }
        case .call(let personaId):
            startCall(personaId: personaId)
        case .connector:
            break
        }
    }

    /// Opens `threadId` directly even if it isn't in the current `sessions.rows` list yet.
    public func openThread(id: String) {
        if let row = sessions.rows.first(where: { $0.id == id }) {
            open(row)
        } else {
            chat?.close()
            chat = makeChat(id: id, title: "Chat", persona: nil, service: service)
        }
    }

    /// Opens `personaId`'s latest thread and marks it to begin a voice call.
    public func startCall(personaId: String) {
        if let row = sessions.rows.first(where: { $0.persona == personaId }) {
            open(row)
        } else if let persona = sessions.personas.first(where: { $0.id == personaId }) {
            newChat = persona
        }
        pendingCallPersonaId = personaId
    }

    /// Delivers an inline APNs notification action (`allow`, `deny`, `say`, `reply`).
    public func handlePushAnswer(_ answer: PushAnswer) async {
        guard let service else { return }
        switch answer.action {
        case .allow:
            guard let item = answer.item else { return }
            try? await service.answer(thread: answer.thread, item: item, option: "allow", value: nil, passkey: nil)
        case .deny:
            guard let item = answer.item else { return }
            try? await service.answer(thread: answer.thread, item: item, option: "deny", value: nil, passkey: nil)
        case .say(let text):
            guard let item = answer.item else { return }
            try? await service.answer(thread: answer.thread, item: item, option: "say", value: text, passkey: nil)
        case .reply(let text):
            _ = try? await service.send(thread: answer.thread, text: text, randomId: randomID(), files: [])
        }
        await refresh()
    }

    /// Registers this device's APNs hex token with the hub (`POST /push/apns`).
    public func registerApns(token: String, env: ApnsEnvironment? = AppModel.defaultApnsEnv) async {
        apnsToken = token
        guard let surface = surfaceService else { return }
        do {
            pushStatus = try await surface.registerApns(token: token, env: env)
            pushEndpoints = (try? await surface.pushEndpoints()) ?? pushEndpoints
            notificationsEnabled = true
            onNotificationsEnabledChange?(true)
        } catch {
            pushStatus = error.localizedDescription
        }
    }

    /// Unregisters this device's APNs token from the hub (`DELETE /push/apns`).
    public func unregisterApns(env: ApnsEnvironment? = AppModel.defaultApnsEnv) async {
        guard let surface = surfaceService, let token = apnsToken else {
            notificationsEnabled = false
            onNotificationsEnabledChange?(false)
            return
        }
        do {
            pushStatus = try await surface.unregisterApns(token: token, env: env)
            pushEndpoints = (try? await surface.pushEndpoints()) ?? []
            apnsToken = nil
            notificationsEnabled = false
            onNotificationsEnabledChange?(false)
        } catch {
            pushStatus = error.localizedDescription
        }
    }

    /// Registers an ActivityKit push-to-start (`activity == nil`) or per-activity update token.
    public func registerActivity(
        token: String, activity: String?, env: ApnsEnvironment? = AppModel.defaultApnsEnv
    ) async {
        guard let surface = surfaceService else { return }
        _ = try? await surface.registerActivity(token: token, activity: activity, env: env)
    }

    /// Refreshes registered APNs endpoints for this device (`GET /push/endpoints`).
    public func refreshPushStatus() async {
        guard let surface = surfaceService else { return }
        if let endpoints = try? await surface.pushEndpoints() {
            pushEndpoints = endpoints
            notificationsEnabled = !endpoints.isEmpty
        }
    }

    /// Sends a test push alert to this device (`POST /push/test`).
    public func sendTestPush() async {
        guard let surface = surfaceService else { return }
        do {
            pushStatus = try await surface.pushTest()
        } catch {
            pushStatus = error.localizedDescription
        }
    }

    /// Builds a `QuickComposerModel` bound to this `AppModel`.
    public func makeQuickComposer() -> QuickComposerModel {
        QuickComposerModel(app: self)
    }

    /// Builds a `NotchIslandModel` bound to this `AppModel`'s current `SurfaceService`.
    public func makeNotchIsland() -> NotchIslandModel {
        let model = NotchIslandModel(serviceProvider: { [weak self] in self?.surfaceService })
        model.updatePersonas(sessions.personas)
        return model
    }

    public static var defaultApnsEnv: ApnsEnvironment {
        #if DEBUG
            return .sandbox
        #else
            return .production
        #endif
    }

    private func derivedSnapshot(now: UInt64) -> CachedSnapshot {
        let asks = sessions.rows.filter { $0.tone == .needs }.map { row in
            CachedGlanceRow(
                thread: row.id, title: row.title, persona: row.persona, name: row.title,
                line: row.last, since: row.at ?? now)
        }
        let running = sessions.rows.filter { $0.tone == .working }.map { row in
            CachedGlanceRow(
                thread: row.id, title: row.title, persona: row.persona, name: row.title,
                line: row.last, since: row.at ?? now)
        }
        return CachedSnapshot(time: now, asks: asks, blocked: [], running: running)
    }
}
