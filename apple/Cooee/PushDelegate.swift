// APNs, UserNotifications, and ActivityKit token bridge for Cooee.
import ActivityKit
import CooeeFFI
import CooeeUI
import Foundation
import UIKit
import UserNotifications

internal final class PushDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate,
    @unchecked Sendable
{
    private static let disabledKey = "cooee.notifications.disabled"

    @MainActor internal static var notificationsDisabled: Bool {
        get { UserDefaults.standard.bool(forKey: disabledKey) }
        set { UserDefaults.standard.set(newValue, forKey: disabledKey) }
    }

    /// Shows `content` as a notification of the app's own.
    internal static func tell(_ content: UNNotificationContent) async {
        let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
        try? await UNUserNotificationCenter.current().add(request)
    }

    /// Ends the running Live Activities and returns their ids.
    @MainActor internal static func endActivities() -> [String] {
        let running = Set(Activity<CooeeActivity>.activities.map(\.id))
        Task {
            for activity in Activity<CooeeActivity>.activities where running.contains(activity.id) {
                await activity.end(nil, dismissalPolicy: .immediate)
            }
        }
        return Array(running)
    }

    @MainActor internal static func requestAuthorization() async {
        let center = UNUserNotificationCenter.current()
        let granted = (try? await center.requestAuthorization(options: [.alert, .sound, .badge])) ?? false
        guard granted else { return }
        notificationsDisabled = false
        UIApplication.shared.registerForRemoteNotifications()
    }

    internal func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        setupNotifications()
        Self.followActivityTokens(of: Launch.shared.push)
        Self.catchUpWhenActive(Launch.shared.push)
        return true
    }

    internal func application(
        _ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data
    ) {
        let hex = deviceToken.map { String(format: "%02x", $0) }.joined()
        Task { @MainActor in
            guard !Self.notificationsDisabled else { return }
            await Launch.shared.push.register(token: hex)
        }
    }

    internal func application(
        _ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error
    ) {
        Task { @MainActor in
            Launch.shared.push.status = error.localizedDescription
        }
    }

    nonisolated internal func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        let payload = PushPayload(content: notification.request.content)
        let activeThread = await MainActor.run { Launch.shared.chat?.id }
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
            await Launch.shared.handlePushAnswer(answer)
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
            identifier: "reply", title: "Reply", options: [.authenticationRequired],
            textInputButtonTitle: "Send", textInputPlaceholder: "Message…")
        let replyCategory = UNNotificationCategory(
            identifier: "reply", actions: [reply], intentIdentifiers: [])

        center.setNotificationCategories([approval, replyCategory])
        Task { @MainActor in
            guard !Self.notificationsDisabled else { return }
            let settings = await center.notificationSettings()
            if settings.authorizationStatus == .authorized {
                UIApplication.shared.registerForRemoteNotifications()
            }
        }
    }

    @MainActor private static func catchUpWhenActive(_ push: PushModel) {
        activityTasks.append(Task { @MainActor in
            for await _ in NotificationCenter.default.notifications(named: UIApplication.didBecomeActiveNotification) {
                push.catchUp()
            }
        })
    }

    @MainActor private static var activityTasks: [Task<Void, Never>] = []

    @MainActor private static func followActivityTokens(of push: PushModel) {
        activityTasks.append(Task { @MainActor in
            for await tokenData in Activity<CooeeActivity>.pushToStartTokenUpdates {
                let hex = tokenData.map { String(format: "%02x", $0) }.joined()
                await push.registerActivity(token: hex, activity: nil)
            }
        })
        activityTasks.append(Task { @MainActor in
            for await activity in Activity<CooeeActivity>.activityUpdates {
                let activityId = activity.id
                let updates = activity.pushTokenUpdates
                Self.activityTasks.append(Task { @MainActor in
                    for await tokenData in updates {
                        let hex = tokenData.map { String(format: "%02x", $0) }.joined()
                        await push.registerActivity(token: hex, activity: activityId)
                    }
                })
            }
        })
    }
}
