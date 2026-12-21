// Global shortcut quick composer & hold-to-talk over any app:
// tap hotkey (`⌥Space`) toggles floating quick composer; hold hotkey (>= 350ms) starts hold-to-talk voice capture
// over any app using the Wave 8 Rust-backed `DictationModel`, settling or sending on release.
import CooeeFFI
import Foundation
import Observation

/// Configurable global shortcut descriptor (default: `⌥Space`).
public struct QuickComposerHotkey: Codable, Sendable, Equatable {
    /// Carbon virtual key code (49 = Space).
    public var keyCode: UInt32
    /// Modifier bitmask (Option = 0x0800 in Carbon `optionKey`).
    public var modifiers: UInt32
    /// Human-readable shortcut badge.
    public var label: String

    public static let optionSpace = QuickComposerHotkey(keyCode: 49, modifiers: 0x0800, label: "⌥Space")

    public init(keyCode: UInt32, modifiers: UInt32, label: String) {
        self.keyCode = keyCode
        self.modifiers = modifiers
        self.label = label
    }
}

/// Pure tap-vs-hold state machine for the global quick-composer shortcut.
public struct QuickHotkeyMachine: Sendable, Equatable {
    public enum Decision: Sendable, Equatable {
        case none
        case openComposer
        case closeComposer
        case beginHoldToTalk
        case endHoldToTalk
    }

    public static let holdThreshold: TimeInterval = 0.35

    public private(set) var isVisible = false
    public private(set) var isHoldingToTalk = false
    private var pressedAt: Date?
    private var wasVisibleOnDown = false

    public init() {}

    public mutating func open() {
        isVisible = true
    }

    public mutating func dismiss() {
        isVisible = false
        isHoldingToTalk = false
        pressedAt = nil
    }

    public mutating func keyDown(at now: Date) -> Decision {
        guard pressedAt == nil else { return .none }
        pressedAt = now
        wasVisibleOnDown = isVisible
        if !isVisible {
            isVisible = true
            return .openComposer
        }
        return .none
    }

    /// Fires once the key has remained held past `holdThreshold`.
    public mutating func holdTimerFired() -> Decision {
        guard pressedAt != nil, !isHoldingToTalk else { return .none }
        isVisible = true
        isHoldingToTalk = true
        return .beginHoldToTalk
    }

    public mutating func keyUp(at now: Date) -> Decision {
        guard let downAt = pressedAt else { return .none }
        pressedAt = nil
        if isHoldingToTalk {
            isHoldingToTalk = false
            return .endHoldToTalk
        }
        let elapsed = now.timeIntervalSince(downAt)
        if elapsed >= Self.holdThreshold {
            return .endHoldToTalk
        }
        if wasVisibleOnDown {
            isVisible = false
            return .closeComposer
        }
        return .none
    }
}

/// `@Observable` state driving the floating Quick Composer & Hold-to-Talk HUD over any app.
@MainActor @Observable
public final class QuickComposerModel {
    public private(set) var machine = QuickHotkeyMachine()
    public var hotkey: QuickComposerHotkey = .optionSpace
    public var selectedPersonaId: String?
    public var text = ""
    public var sending = false
    public var autoSendHoldToTalk = false
    public var status: String?
    public var error: String?
    public let dictation: DictationModel

    public var isVisible: Bool { machine.isVisible }
    public var isHoldingToTalk: Bool { machine.isHoldingToTalk }

    @ObservationIgnored private weak var app: AppModel?
    @ObservationIgnored private let holdDelay: Duration
    @ObservationIgnored private var holdTask: Task<Void, Never>?
    @ObservationIgnored public var onVisibilityChange: ((Bool) -> Void)?

    public init(
        app: AppModel?,
        dictation: DictationModel = DictationModel(),
        holdDelay: Duration = .milliseconds(350)
    ) {
        self.app = app
        self.dictation = dictation
        self.holdDelay = holdDelay
    }

    public var personas: [PersonaCard] { app?.sessions.personas ?? [] }

    public var selectedPersona: PersonaCard? {
        if let id = selectedPersonaId, let found = personas.first(where: { $0.id == id }) {
            return found
        }
        return personas.first { $0.chief } ?? personas.first
    }

    public func selectPersona(_ id: String) {
        selectedPersonaId = id
        status = nil
        error = nil
    }

    public func selectNextPersona() {
        let list = personas
        guard !list.isEmpty else { return }
        guard let current = selectedPersona, let idx = list.firstIndex(where: { $0.id == current.id }) else {
            selectedPersonaId = list.first?.id
            return
        }
        selectedPersonaId = list[(idx + 1) % list.count].id
    }

    public func open() {
        machine.open()
        status = nil
        error = nil
        onVisibilityChange?(true)
    }

    public func dismiss() {
        holdTask?.cancel()
        holdTask = nil
        dictation.close()
        machine.dismiss()
        status = nil
        error = nil
        onVisibilityChange?(false)
    }

    public func hotkeyDown(at now: Date = .now) {
        let decision = machine.keyDown(at: now)
        if decision == .openComposer {
            status = nil
            error = nil
            onVisibilityChange?(true)
        }
        holdTask?.cancel()
        let delay = holdDelay
        holdTask = Task { [weak self] in
            try? await Task.sleep(for: delay)
            guard !Task.isCancelled, let self else { return }
            if self.machine.holdTimerFired() == .beginHoldToTalk {
                await self.startHoldToTalk()
            }
        }
    }

    public func hotkeyUp(at now: Date = .now) async {
        holdTask?.cancel()
        holdTask = nil
        switch machine.keyUp(at: now) {
        case .closeComposer:
            dictation.close()
            onVisibilityChange?(false)
        case .endHoldToTalk:
            await finishHoldToTalk()
        default:
            break
        }
    }

    public func startHoldToTalk() async {
        error = nil
        status = "Listening…"
        let hints = personas.map(\.name)
        await dictation.start(hints: hints)
        if let err = dictation.error {
            error = err
            status = nil
        }
    }

    public func finishHoldToTalk() async {
        status = nil
        await dictation.send { [weak self] spoken in
            guard let self else { return }
            let trimmed = spoken.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return }
            self.text = self.text.isEmpty ? trimmed : "\(self.text) \(trimmed)"
        }
        if autoSendHoldToTalk, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            await send()
        }
    }

    @discardableResult
    public func send() async -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !sending else { return false }
        guard let app, let service = app.service else {
            error = "Pair a cooee server first."
            return false
        }
        guard let persona = selectedPersona else {
            error = "No persona available."
            return false
        }
        sending = true
        error = nil
        defer { sending = false }
        do {
            let key = randomID()
            if let existing = app.sessions.rows.first(where: { $0.persona == persona.id }) {
                _ = try await service.send(thread: existing.id, text: trimmed, randomId: key, files: [])
            } else {
                _ = try await service.start(
                    persona: persona.id, agent: persona.agent, text: trimmed, randomId: key, files: [])
            }
            text = ""
            status = "Sent to \(persona.name)"
            await app.refresh()
            dismiss()
            return true
        } catch {
            self.error = error.localizedDescription
            return false
        }
    }
}
