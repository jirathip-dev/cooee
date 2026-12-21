// Floating Quick Composer & Hold-to-Talk HUD view (`QuickComposerView`), plus macOS `QuickComposerPanel`
// (`NSPanel` floating over all Spaces & full-screen apps) and Carbon `GlobalHotkeyMonitor` (`⌥Space` press & release).
import CooeeFFI
import SwiftUI

/// Floating Quick Composer & Hold-to-Talk pill view usable in the macOS floating panel and snapshot tests.
public struct QuickComposerView: View {
    @Environment(\.look) private var look
    @Bindable private var model: QuickComposerModel
    @FocusState private var fieldFocused: Bool

    public init(model: QuickComposerModel) {
        self.model = model
    }

    public var body: some View {
        let palette = look.palette
        VStack(alignment: .leading, spacing: 12) {
            personaStrip
            composerRow
            if model.dictation.active || model.isHoldingToTalk {
                holdToTalkStrip
            }
            footerRow
        }
        .padding(14)
        .frame(width: 520)
        .foregroundStyle(palette.foreground)
        .surface(look, radius: 22)
        .overlay {
            RoundedRectangle(cornerRadius: look.radius(22), style: .continuous)
                .strokeBorder(model.isHoldingToTalk ? palette.red.opacity(0.75) : palette.edge, lineWidth: 1)
        }
        .shadow(color: .black.opacity(0.28), radius: 24, y: 12)
        .onAppear { fieldFocused = true }
        .onKeyPress(.escape) {
            model.dismiss()
            return .handled
        }
    }

    private var personaStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(model.personas, id: \.id) { persona in
                    let active = model.selectedPersona?.id == persona.id
                    Button { model.selectPersona(persona.id) } label: {
                        HStack(spacing: 6) {
                            BirdView(bird: persona.bird, mood: active && model.isHoldingToTalk ? .working : .idle, size: 22)
                            Text(persona.name).ui(13, active ? .semibold : .regular, look)
                        }
                        .padding(.horizontal, 10)
                        .frame(height: 30)
                        .background(
                            active ? look.palette.lead.opacity(0.22) : look.palette.card.opacity(0.6),
                            in: .capsule
                        )
                        .overlay {
                            Capsule().strokeBorder(active ? look.palette.lead : .clear, lineWidth: 1)
                        }
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private var composerRow: some View {
        let palette = look.palette
        let target = model.selectedPersona?.name ?? "cooee"
        let trimmed = model.text.trimmingCharacters(in: .whitespacesAndNewlines)
        return HStack(spacing: 8) {
            TextField("Ask \(target)…", text: $model.text, axis: .vertical)
                .textFieldStyle(.plain)
                .ui(16, .regular, look)
                .lineLimit(1...4)
                .focused($fieldFocused)
                .onSubmit { Task { await model.send() } }

            micButton

            Button { Task { await model.send() } } label: {
                Image(systemName: "arrow.up")
                    .font(.system(size: 15, weight: .bold))
                    .foregroundStyle(.black)
                    .frame(width: 34, height: 34)
                    .background(trimmed.isEmpty ? palette.mute.opacity(0.4) : palette.lead, in: .circle)
            }
            .buttonStyle(.plain)
            .disabled(trimmed.isEmpty || model.sending)
            .accessibilityLabel("Send")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background(palette.background.opacity(0.75), in: RoundedRectangle(cornerRadius: look.radius(16)))
    }

    private var micButton: some View {
        let listening = model.dictation.active || model.isHoldingToTalk
        let palette = look.palette
        return Button {
            Task {
                if listening {
                    await model.finishHoldToTalk()
                } else {
                    await model.startHoldToTalk()
                }
            }
        } label: {
            Image(systemName: listening ? "stop.fill" : "mic.fill")
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(listening ? .white : palette.foreground)
                .frame(width: 34, height: 34)
                .background(listening ? palette.red : palette.card, in: .circle)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(listening ? "Stop dictating" : "Dictate")
    }

    private var holdToTalkStrip: some View {
        let bird = model.selectedPersona?.bird ?? PersonaBird(species: .galah, colorway: 0)
        return HStack(spacing: 10) {
            WaveformView(bird: bird, mood: .speaking, audioLevel: model.dictation.level)
                .frame(width: 72, height: 26)
            Text(model.dictation.text.isEmpty ? "Listening… release \(model.hotkey.label) to finish" : model.dictation.text)
                .ui(13, .regular, look)
                .foregroundStyle(look.palette.mute)
                .lineLimit(2)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 6)
    }

    private var footerRow: some View {
        let palette = look.palette
        return HStack(spacing: 10) {
            if let error = model.error {
                Text(error).ui(12, .medium, look).foregroundStyle(palette.red).lineLimit(1)
            } else if let status = model.status {
                Text(status).ui(12, .medium, look).foregroundStyle(palette.cyan).lineLimit(1)
            } else {
                Text("Tap \(model.hotkey.label) to type · Hold to talk")
                    .ui(11, .regular, look)
                    .foregroundStyle(palette.mute)
            }
            Spacer()
            Text("↩ Send · ⎋ Close")
                .ui(11, .regular, look)
                .foregroundStyle(palette.mute)
        }
        .padding(.horizontal, 4)
    }
}

#if os(macOS)
    import AppKit
    import Carbon.HIToolbox

    /// Borderless floating `NSPanel` hosting `QuickComposerView` over any app / full-screen space.
    @MainActor
    public final class QuickComposerPanel {
        private let panel: NSPanel
        private let model: QuickComposerModel
        private var hotkeyMonitor: GlobalHotkeyMonitor?
        private var resignObserver: NSObjectProtocol?

        public init(model: QuickComposerModel) {
            self.model = model
            self.panel = KeyablePanel(
                contentRect: CGRect(x: 0, y: 0, width: 540, height: 220),
                styleMask: [.borderless, .nonactivatingPanel],
                backing: .buffered,
                defer: false
            )
            configurePanel()
            model.onVisibilityChange = { [weak self] visible in
                if visible { self?.show() } else { self?.hide() }
            }
        }

        public func start() {
            guard hotkeyMonitor == nil else { return }
            let monitor = GlobalHotkeyMonitor(
                hotkey: model.hotkey,
                onPress: { [weak self] in self?.model.hotkeyDown() },
                onRelease: { [weak self] in
                    guard let self else { return }
                    Task { @MainActor in await self.model.hotkeyUp() }
                }
            )
            monitor.start()
            hotkeyMonitor = monitor
        }

        public func stop() {
            hotkeyMonitor?.stop()
            hotkeyMonitor = nil
            if let resignObserver {
                NotificationCenter.default.removeObserver(resignObserver)
                self.resignObserver = nil
            }
            hide()
        }

        public func show() {
            let view = QuickComposerView(model: model)
                .padding(10)
                .environment(\.look, Look(palette: .cooeeDark, mode: .modern))
            let hosting = NSHostingView(rootView: view)
            hosting.layoutSubtreeIfNeeded()
            let fit = hosting.fittingSize
            let size = CGSize(width: max(540, fit.width), height: max(150, fit.height))
            panel.contentView = hosting
            if let screen = NSScreen.main ?? NSScreen.screens.first {
                let x = screen.visibleFrame.midX - size.width / 2
                let y = screen.visibleFrame.maxY - size.height - 110
                panel.setFrame(CGRect(x: x, y: y, width: size.width, height: size.height), display: true)
            }
            panel.makeKeyAndOrderFront(nil)
            NSApp.activate()
        }

        public func hide() {
            panel.orderOut(nil)
        }

        private func configurePanel() {
            panel.level = .floating
            panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
            panel.isOpaque = false
            panel.backgroundColor = .clear
            panel.hasShadow = false
            panel.hidesOnDeactivate = false
            resignObserver = NotificationCenter.default.addObserver(
                forName: NSWindow.didResignKeyNotification, object: panel, queue: .main
            ) { [weak self] _ in
                Task { @MainActor [weak self] in
                    guard let self, !self.model.isHoldingToTalk, !self.model.dictation.active else { return }
                    self.model.dismiss()
                }
            }
        }
    }

    private final class KeyablePanel: NSPanel {
        override var canBecomeKey: Bool { true }
        override var canBecomeMain: Bool { false }
    }

    /// System-wide hotkey monitor using Carbon `RegisterEventHotKey` for both key-down and key-up events.
    @MainActor
    public final class GlobalHotkeyMonitor {
        private static let signature: OSType = 0x434F_4F45 // "COOE"
        private static var active: [UInt32: GlobalHotkeyMonitor] = [:]
        private static var nextId: UInt32 = 1

        private let id: UInt32
        private let hotkey: QuickComposerHotkey
        private let onPress: @MainActor () -> Void
        private let onRelease: @MainActor () -> Void
        private var hotKeyRef: EventHotKeyRef?
        private var handlerRef: EventHandlerRef?

        public init(
            hotkey: QuickComposerHotkey,
            onPress: @escaping @MainActor () -> Void,
            onRelease: @escaping @MainActor () -> Void
        ) {
            self.id = Self.nextId
            Self.nextId &+= 1
            self.hotkey = hotkey
            self.onPress = onPress
            self.onRelease = onRelease
        }

        public func start() {
            guard hotKeyRef == nil else { return }
            Self.active[id] = self
            var specs = [
                EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed)),
                EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyReleased)),
            ]
            InstallEventHandler(
                GetApplicationEventTarget(),
                { _, event, _ -> OSStatus in
                    guard let event else { return noErr }
                    var hotKeyID = EventHotKeyID()
                    let status = GetEventParameter(
                        event,
                        EventParamName(kEventParamDirectObject),
                        EventParamType(typeEventHotKeyID),
                        nil,
                        MemoryLayout<EventHotKeyID>.size,
                        nil,
                        &hotKeyID
                    )
                    guard status == noErr, hotKeyID.signature == GlobalHotkeyMonitor.signature else {
                        return OSStatus(eventNotHandledErr)
                    }
                    let kind = GetEventKind(event)
                    let targetId = hotKeyID.id
                    Task { @MainActor in
                        guard let monitor = GlobalHotkeyMonitor.active[targetId] else { return }
                        if kind == UInt32(kEventHotKeyPressed) {
                            monitor.onPress()
                        } else if kind == UInt32(kEventHotKeyReleased) {
                            monitor.onRelease()
                        }
                    }
                    return noErr
                },
                specs.count,
                &specs,
                nil,
                &handlerRef
            )
            let hotKeyID = EventHotKeyID(signature: Self.signature, id: id)
            RegisterEventHotKey(
                hotkey.keyCode, hotkey.modifiers, hotKeyID, GetApplicationEventTarget(), 0, &hotKeyRef
            )
        }

        public func stop() {
            if let hotKeyRef { UnregisterEventHotKey(hotKeyRef) }
            if let handlerRef { RemoveEventHandler(handlerRef) }
            hotKeyRef = nil
            handlerRef = nil
            Self.active.removeValue(forKey: id)
        }
    }
#endif
