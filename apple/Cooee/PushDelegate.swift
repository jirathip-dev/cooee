// APNs, UserNotifications, and ActivityKit token bridge for Cooee (iOS & macOS).
import CooeeFFI
import CooeeUI
import Foundation
import UserNotifications

#if os(iOS)
    import ActivityKit
    import UIKit
    internal typealias PlatformApplicationDelegate = UIApplicationDelegate
    internal typealias PlatformApplication = UIApplication
#else
    import AppKit
    internal typealias PlatformApplicationDelegate = NSApplicationDelegate
    internal typealias PlatformApplication = NSApplication
#endif

internal final class PushDelegate: NSObject, PlatformApplicationDelegate, UNUserNotificationCenterDelegate,
    @unchecked Sendable
{
    @MainActor internal static weak var activeApp: AppModel?
    @MainActor private static var pendingToken: String?
    @MainActor private static var pendingAnswers: [PushAnswer] = []
    private static let disabledKey = "cooee.notifications.disabled"

    @MainActor internal static var notificationsDisabled: Bool {
        get { UserDefaults.standard.bool(forKey: disabledKey) }
        set { UserDefaults.standard.set(newValue, forKey: disabledKey) }
    }

    @MainActor internal static func attach(app: AppModel) {
        activeApp = app
        if let token = pendingToken {
            pendingToken = nil
            Task { await app.registerApns(token: token) }
        }
        if !pendingAnswers.isEmpty {
            let queued = pendingAnswers
            pendingAnswers = []
            Task {
                for answer in queued {
                    await app.handlePushAnswer(answer)
                }
            }
        }
        #if os(iOS)
            startActivityTokenObservers(app: app)
        #endif
    }

    @MainActor internal static func requestAuthorization() async {
        let center = UNUserNotificationCenter.current()
        let granted = (try? await center.requestAuthorization(options: [.alert, .sound, .badge])) ?? false
        guard granted else { return }
        notificationsDisabled = false
        PlatformApplication.shared.registerForRemoteNotifications()
    }

    #if os(iOS)
        internal func application(
            _ application: UIApplication,
            didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
        ) -> Bool {
            setupNotifications()
            return true
        }
    #else
        internal func applicationDidFinishLaunching(_ notification: Notification) {
            setupNotifications()
        }
    #endif

    internal func application(
        _ application: PlatformApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data
    ) {
        let hex = deviceToken.map { String(format: "%02x", $0) }.joined()
        Task { @MainActor in
            guard !Self.notificationsDisabled else { return }
            if let app = Self.activeApp {
                await app.registerApns(token: hex)
            } else {
                Self.pendingToken = hex
            }
        }
    }

    internal func application(
        _ application: PlatformApplication, didFailToRegisterForRemoteNotificationsWithError error: Error
    ) {
        Task { @MainActor in
            Self.activeApp?.pushStatus = error.localizedDescription
        }
    }

    nonisolated internal func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        let payload = PushPayload(content: notification.request.content)
        let activeThread = await MainActor.run { Self.activeApp?.chat?.id }
        return PushPayload.presentationOptions(for: payload, activeThread: activeThread)
    }

    nonisolated internal func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse
    ) async {
        let content = response.notification.request.content
        let replyText = (response as? UNTextInputNotificationResponse)?.userText
        guard let resolved = PushPayload.resolve(
            actionIdentifier: response.actionIdentifier,
            content: content,
            replyText: replyText
        ) else { return }
        switch resolved {
        case .openThread(let thread):
            await MainActor.run { SurfaceRouter.open(.thread(thread)) }
        case .answer(let answer):
            let app = await MainActor.run { () -> AppModel? in
                if let app = Self.activeApp { return app }
                Self.pendingAnswers.append(answer)
                return nil
            }
            if let app {
                await app.handlePushAnswer(answer)
            }
        }
    }

    @MainActor private func setupNotifications() {
        let center = UNUserNotificationCenter.current()
        center.delegate = self

        let allow = UNNotificationAction(
            identifier: "allow", title: "Allow", options: [.authenticationRequired])
        let deny = UNNotificationAction(
            identifier: "deny", title: "Deny", options: [.destructive, .authenticationRequired])
        let say = UNTextInputNotificationAction(
            identifier: "say", title: "Tell it why", options: [.authenticationRequired],
            textInputButtonTitle: "Send", textInputPlaceholder: "Reply…")
        let approval = UNNotificationCategory(
            identifier: "approval", actions: [allow, deny, say], intentIdentifiers: [])

        let reply = UNTextInputNotificationAction(
            identifier: "reply", title: "Reply", options: [],
            textInputButtonTitle: "Send", textInputPlaceholder: "Message…")
        let replyCategory = UNNotificationCategory(
            identifier: "reply", actions: [reply], intentIdentifiers: [])

        center.setNotificationCategories([approval, replyCategory])
        Task { @MainActor in
            guard !Self.notificationsDisabled else { return }
            let settings = await center.notificationSettings()
            if settings.authorizationStatus == .authorized {
                PlatformApplication.shared.registerForRemoteNotifications()
            }
        }
    }

    #if os(iOS)
        @MainActor private static var activityTasks: [Task<Void, Never>] = []

        @MainActor private static func startActivityTokenObservers(app: AppModel) {
            for task in activityTasks { task.cancel() }
            activityTasks.removeAll()
            activityTasks.append(Task { @MainActor [weak app] in
                for await tokenData in Activity<CooeeActivity>.pushToStartTokenUpdates {
                    let hex = tokenData.map { String(format: "%02x", $0) }.joined()
                    await app?.registerActivity(token: hex, activity: nil)
                }
            })
            activityTasks.append(Task { @MainActor [weak app] in
                for await activity in Activity<CooeeActivity>.activityUpdates {
                    let activityId = activity.id
                    let updates = activity.pushTokenUpdates
                    Self.activityTasks.append(Task { @MainActor [weak app] in
                        for await tokenData in updates {
                            let hex = tokenData.map { String(format: "%02x", $0) }.joined()
                            await app?.registerActivity(token: hex, activity: activityId)
                        }
                    })
                }
            })
        }
    #endif
}
