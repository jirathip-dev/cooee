// The cooee app for iPhone, iPad, and Mac: thin SwiftUI shell over the Rust core (`cooee-core`).
//
// Launch flags: `COOEE_SERVER` / `COOEE_TOKEN` in the environment, else credentials in the shared Keychain.
// `-fixtures` loads sample fixtures with no server; `-look terminal|scene` sets the look; `-chat <id>` opens
// a chat at launch; `-panel`, `-settings <section>`, and `-pair` open those screens at launch.
import CooeeFFI
import CooeeUI
import SwiftUI

#if os(macOS)
    import AppKit
#else
    import UIKit
#endif

@main
internal struct CooeeApp: App {
    #if os(iOS)
        @UIApplicationDelegateAdaptor(PushDelegate.self) private var delegate
    #else
        @NSApplicationDelegateAdaptor(PushDelegate.self) private var delegate
    #endif

    @State private var app = Launch.app()

    #if os(macOS)
        @State private var macSurfaces = MacSurfaceCoordinator()
        @Environment(\.openWindow) private var openWindow
    #endif

    internal init() {
        CooeeShortcuts.updateAppShortcutParameters()
    }

    internal var body: some Scene {
        #if os(macOS)
            WindowGroup(id: "main") {
                RootView(app: app, openTerminalWindow: { openWindow(id: "terminal") })
                    .task { await startApp() }
            }
            .defaultSize(width: 1280, height: 800)
            .commands {
                CommandGroup(replacing: .appSettings) {
                    Button("Settings…") {
                        openMainAndSettings()
                    }
                    .keyboardShortcut(",", modifiers: .command)
                }
            }

            Window("Terminal", id: "terminal") {
                TerminalView(model: app.terminalModel)
                    .environment(\.look, Look(palette: .cooeeDark, mode: app.mode))
            }
            .defaultSize(width: 780, height: 520)

            MenuBarExtra {
                MenuBarPanel(
                    MenuBarGlance(app: app),
                    shortcutHint: macSurfaces.hotkeyHint,
                    onAction: handleMenuBarAction
                )
                .environment(\.look, Look(palette: .cooeeDark, mode: app.mode))
            } label: {
                MenuBarIcon(dot: MenuBarGlance(app: app).showsDot)
            }
            .menuBarExtraStyle(.window)
        #else
            WindowGroup {
                RootView(app: app, openTerminalWindow: nil)
                    .task { await startApp() }
            }
        #endif
    }

    @MainActor private func startApp() async {
        app.notificationsEnabled = !PushDelegate.notificationsDisabled
        app.onAppIconChange = { AppIconLive.apply($0) }
        app.onRequestPushRegistration = { await PushDelegate.requestAuthorization() }
        app.onNotificationsEnabledChange = { PushDelegate.notificationsDisabled = !$0 }
        AppIconLive.apply(app.appIcon)
        PushDelegate.attach(app: app)
        #if os(macOS)
            macSurfaces.start(app: app) { threadId in
                bringMainWindowToFront()
                if let threadId {
                    SurfaceRouter.open(.thread(threadId))
                }
            }
        #endif
        await Launch.open(app)
    }

    #if os(macOS)
        @MainActor private func handleMenuBarAction(_ action: MenuBarPanel.Action) {
            switch action {
            case .chat(let threadId):
                bringMainWindowToFront()
                SurfaceRouter.open(.thread(threadId))
            case .quickComposer:
                macSurfaces.toggleQuickComposer()
            case .openMain:
                bringMainWindowToFront()
            case .settings:
                openMainAndSettings()
            case .quit:
                NSApplication.shared.terminate(nil)
            }
        }

        @MainActor private func openMainAndSettings() {
            bringMainWindowToFront()
            app.openSettings()
        }

        @MainActor private func bringMainWindowToFront() {
            openWindow(id: "main")
            NSApplication.shared.activate()
        }
    #endif
}

#if os(macOS)
    @MainActor
    internal final class MacSurfaceCoordinator {
        private var notchPanel: NotchPanel?
        private var quickPanel: QuickComposerPanel?
        private var quickModel: QuickComposerModel?
        private var hotkeyMonitor: GlobalHotkeyMonitor?
        internal let hotkeyHint = QuickComposerHotkey.optionSpace.label

        internal func start(app: AppModel, onFront: @escaping @MainActor (String?) -> Void) {
            guard notchPanel == nil else { return }
            let islandModel = app.makeNotchIsland()
            let notch = NotchPanel(model: islandModel) { threadId in
                onFront(threadId)
            }
            notch.start()
            notchPanel = notch

            let composer = app.makeQuickComposer()
            let panel = QuickComposerPanel(model: composer)
            composer.onVisibilityChange = { [weak panel] visible in
                if visible {
                    panel?.show()
                } else {
                    panel?.hide()
                }
            }
            quickModel = composer
            quickPanel = panel

            let monitor = GlobalHotkeyMonitor(
                hotkey: .optionSpace,
                onPress: { [weak composer] in composer?.hotkeyDown() },
                onRelease: { [weak composer] in
                    Task { @MainActor in await composer?.hotkeyUp() }
                }
            )
            monitor.start()
            hotkeyMonitor = monitor
        }

        internal func toggleQuickComposer() {
            guard let composer = quickModel else { return }
            if composer.isVisible {
                composer.dismiss()
            } else {
                composer.open()
            }
        }
    }
#endif

@MainActor
internal enum Launch {
    internal static let arguments = ProcessInfo.processInfo.arguments

    internal static func value(_ flag: String) -> String? {
        guard let idx = arguments.firstIndex(of: flag), arguments.indices.contains(idx + 1) else { return nil }
        let next = arguments[idx + 1]
        return next.hasPrefix("-") ? nil : next
    }

    internal static func app() -> AppModel {
        ServerKeychain.purgeLegacyDefaults()
        let app = AppModel.launch(
            arguments: arguments,
            environment: ProcessInfo.processInfo.environment,
            credentials: ServerKeychain(),
            device: device
        )
        app.glanceFolder = GlanceCache.sharedFolder
        return app
    }

    internal static var device: String {
        #if os(macOS)
            "Mac"
        #else
            UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
        #endif
    }

    internal static func open(_ app: AppModel) async {
        if let id = value("-chat") {
            await app.refresh()
            try? await Task.sleep(for: .milliseconds(300))
            if let row = app.sessions.rows.first(where: { $0.id == id }) { app.open(row) }
        }
        if arguments.contains("-panel"), app.chat != nil {
            try? await Task.sleep(for: .milliseconds(150))
            app.showPanel = true
        }
        if let sectionName = value("-settings"), let section = SettingsSection(rawValue: sectionName) {
            app.openSettings(section)
        } else if arguments.contains("-settings") {
            app.openSettings()
        } else if arguments.contains("-pair") {
            app.showPairing = true
        }
    }
}
