// Mac notch island floating AppKit `NSPanel` (`docs/design/notch-island/README.md`):
// sits at `mainMenuWindow + 3` over all Spaces and full-screen apps, passes clicks through until
// the pointer enters the pill, and observes screen lock/unlock & sleep/wake for iPhone Live Activity handoff.
#if os(macOS)
    import AppKit
    import SwiftUI

    @MainActor
    public final class NotchPanel {
        private static let canvasSize = CGSize(width: NotchMetrics.expanded + 40, height: 560)

        private let panel: NSPanel
        private let model: NotchIslandModel
        private let onFront: (String) -> Void
        private var pill = CGRect.zero
        private var inside = false
        private var monitors: [Any] = []
        private var tasks: [Task<Void, Never>] = []

        public init(model: NotchIslandModel, onFront: @escaping (String) -> Void) {
            self.model = model
            self.onFront = onFront
            self.panel = NSPanel(
                contentRect: .zero,
                styleMask: [.borderless, .nonactivatingPanel],
                backing: .buffered,
                defer: false
            )
            configurePanel()
        }

        public func start() {
            place()
            model.start()
            installMonitors()
            observeScreenAndLock()
            panel.orderFrontRegardless()
        }

        public func stop() {
            model.stop()
            for monitor in monitors { NSEvent.removeMonitor(monitor) }
            monitors.removeAll()
            for task in tasks { task.cancel() }
            tasks.removeAll()
            panel.orderOut(nil)
        }

        private func configurePanel() {
            panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.mainMenuWindow)) + 3)
            panel.collectionBehavior = [.canJoinAllSpaces, .stationary, .fullScreenAuxiliary, .ignoresCycle]
            panel.isOpaque = false
            panel.backgroundColor = .clear
            panel.hasShadow = false
            panel.ignoresMouseEvents = true
            panel.acceptsMouseMovedEvents = true
        }

        private func place() {
            guard let screen = NSScreen.screens.first else { return }
            let notchWidth = screen.auxiliaryTopLeftArea.flatMap { left in
                screen.auxiliaryTopRightArea.map { screen.frame.width - left.width - $0.width }
            }
            let size = Self.canvasSize
            let island = NotchIslandView(
                model: model,
                notch: notchWidth,
                onFrame: { [weak self] in self?.pill = $0 },
                onFront: onFront
            )
            panel.contentView = NSHostingView(
                rootView: island.frame(width: size.width, height: size.height, alignment: .top)
            )
            panel.setFrame(
                CGRect(
                    x: screen.frame.midX - size.width / 2,
                    y: screen.frame.maxY - size.height,
                    width: size.width,
                    height: size.height
                ),
                display: true
            )
        }

        private func installMonitors() {
            guard monitors.isEmpty else { return }
            if let global = NSEvent.addGlobalMonitorForEvents(matching: .mouseMoved, handler: { [weak self] _ in
                Task { @MainActor [weak self] in self?.handlePointerMove() }
            }) {
                monitors.append(global)
            }
            if let local = NSEvent.addLocalMonitorForEvents(matching: .mouseMoved, handler: { [weak self] event in
                self?.handlePointerMove()
                return event
            }) {
                monitors.append(local)
            }
        }

        private func observeScreenAndLock() {
            guard tasks.isEmpty else { return }
            tasks.append(Task { [weak self] in
                for await _ in NotificationCenter.default.notifications(
                    named: NSApplication.didChangeScreenParametersNotification
                ) {
                    self?.place()
                }
            })
            let distributed = DistributedNotificationCenter.default()
            tasks.append(watch(distributed, "com.apple.screenIsLocked") { [weak self] in self?.model.setLocked(true) })
            tasks.append(watch(distributed, "com.apple.screenIsUnlocked") { [weak self] in self?.model.setLocked(false) })
            let ws = NSWorkspace.shared.notificationCenter
            tasks.append(watch(ws, NSWorkspace.screensDidSleepNotification.rawValue) { [weak self] in
                self?.model.setLocked(true)
            })
            tasks.append(watch(ws, NSWorkspace.screensDidWakeNotification.rawValue) { [weak self] in
                self?.model.setLocked(Self.isScreenLocked())
            })
        }

        private func watch(
            _ center: NotificationCenter, _ name: String, action: @escaping @MainActor () -> Void
        ) -> Task<Void, Never> {
            Task {
                for await _ in center.notifications(named: Notification.Name(name)) {
                    action()
                }
            }
        }

        private func handlePointerMove() {
            let frame = panel.frame
            let shown = CGRect(
                x: frame.minX + pill.minX,
                y: frame.maxY - pill.maxY,
                width: pill.width,
                height: pill.height
            )
            let now = !pill.isEmpty && shown.insetBy(dx: -1, dy: -1).contains(NSEvent.mouseLocation)
            guard now != inside else { return }
            inside = now
            panel.ignoresMouseEvents = !now
            model.setHover(now)
        }

        private static func isScreenLocked() -> Bool {
            let session = CGSessionCopyCurrentDictionary() as NSDictionary?
            return session?["CGSSessionScreenIsLocked"] as? Bool ?? false
        }
    }
#endif
