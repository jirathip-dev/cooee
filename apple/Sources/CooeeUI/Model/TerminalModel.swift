// Shed Terminal model (`@Observable`): pure-Swift screen buffer with cursor `▍`, named key mapping with latching
// ctrl, live SSE stream via `TerminalListener`, read-only agent shell guard, and passkey unlock on 401/403.
import CooeeFFI
import Foundation
import Observation

/// Screen buffer applied from full or incremental `TerminalUpdateInfo` frames (or a plain snapshot).
public struct TerminalScreenState: Equatable, Sendable {
    public var lines: [String]
    public var rows: Int
    public var cols: Int
    public var cursorRow: Int
    public var cursorCol: Int

    public init(lines: [String] = [], rows: Int = 24, cols: Int = 80, cursorRow: Int = 0, cursorCol: Int = 0) {
        self.lines = lines
        self.rows = rows
        self.cols = cols
        self.cursorRow = cursorRow
        self.cursorCol = cursorCol
    }

    public mutating func apply(_ update: TerminalUpdateInfo) {
        let r = max(1, Int(update.rows))
        let c = max(1, Int(update.cols))
        rows = r
        cols = c
        if update.full || lines.count != r {
            lines = Array(repeating: "", count: r)
        }
        for line in update.lines {
            let idx = Int(line.row)
            if idx >= 0 && idx < lines.count {
                lines[idx] = line.text
            }
        }
        cursorRow = min(max(0, Int(update.cursorRow)), max(0, lines.count - 1))
        cursorCol = max(0, Int(update.cursorCol))
    }

    public mutating func applySnapshot(_ snapshot: [String]) {
        lines = snapshot
        rows = max(1, snapshot.count)
        cursorRow = max(0, snapshot.count - 1)
        cursorCol = snapshot.last?.count ?? 0
    }

    /// Inserts the block cursor `▍` into `cursorRow` at `cursorCol` when `showCursor` is true.
    public func renderedLine(at index: Int, showCursor: Bool) -> String {
        let text = index < lines.count ? lines[index] : ""
        guard showCursor, index == cursorRow else { return text }
        let chars = Array(text)
        let col = min(cursorCol, chars.count)
        let prefix = String(chars[..<col])
        let suffix = col < chars.count ? String(chars[col...]) : ""
        return prefix + "▍" + suffix
    }
}

/// Key bar buttons and key chord formatting for `POST /terminals/{name}/keys` (shed key names).
public enum TerminalKey: String, CaseIterable, Identifiable, Sendable {
    case escape = "esc"
    case tab = "tab"
    case up = "up"
    case down = "down"
    case left = "left"
    case right = "right"
    case enter = "enter"
    case backspace = "backspace"

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .escape: "esc"
        case .tab: "tab"
        case .up: "↑"
        case .down: "↓"
        case .left: "←"
        case .right: "→"
        case .enter: "↵"
        case .backspace: "⌫"
        }
    }

    /// Formats a latched Ctrl chord in shed's key syntax (`"c"` -> `"ctrl+c"`).
    public static func ctrl(_ letter: String) -> String? {
        guard let ch = letter.first?.lowercased(), ch.count == 1 else { return nil }
        return "ctrl+\(ch)"
    }
}

internal enum TerminalHeard: Sendable {
    case update(TerminalUpdateInfo)
    case closed(FfiError?)
}

internal final class TerminalEar: TerminalListener, @unchecked Sendable {
    let stream: AsyncStream<TerminalHeard>
    private let continuation: AsyncStream<TerminalHeard>.Continuation

    init() {
        var cont: AsyncStream<TerminalHeard>.Continuation!
        stream = AsyncStream { cont = $0 }
        continuation = cont
    }

    func onUpdate(update: TerminalUpdateInfo) { continuation.yield(.update(update)) }
    func onClosed(error: FfiError?) {
        continuation.yield(.closed(error))
        continuation.finish()
    }
}

@MainActor @Observable
public final class TerminalModel {
    public var shells: [TerminalShellInfo] = []
    public var selected: String?
    public var screen = TerminalScreenState()
    public var locked = false
    public var ctrlLatched = false
    public var busy = false
    public var problem: String?

    @ObservationIgnored private let service: PanelService?
    @ObservationIgnored private let deviceKey: @Sendable (URL) throws -> DeviceKey
    @ObservationIgnored private let ownerConfirm: @Sendable (String) async -> Bool
    @ObservationIgnored private var subscription: TerminalSubscription?
    @ObservationIgnored private var watchTask: Task<Void, Never>?
    /// Bumped on every detach so a superseded watch's late events are dropped.
    @ObservationIgnored internal private(set) var watch: UInt64 = 0

    public init(
        service: PanelService?,
        deviceKey: @escaping @Sendable (URL) throws -> DeviceKey = { try DeviceKeychain(server: $0).key() },
        ownerConfirm: @escaping @Sendable (String) async -> Bool = Owner.confirm
    ) {
        self.service = service
        self.deviceKey = deviceKey
        self.ownerConfirm = ownerConfirm
    }

    public var activeShell: TerminalShellInfo? {
        shells.first { $0.name == selected }
    }

    public var isReadOnly: Bool {
        !(activeShell?.owner ?? false)
    }

    public func load() async {
        guard let service else { return }
        busy = shells.isEmpty
        defer { busy = false }
        do {
            shells = try await service.terminals()
            locked = false
            problem = nil
            if let current = selected, shells.contains(where: { $0.name == current }) {
                await attach(current)
            } else if let first = shells.first?.name {
                await select(first)
            } else {
                detach()
                screen = TerminalScreenState()
            }
        } catch let err as FfiError {
            handleError(err)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func select(_ name: String) async {
        selected = name
        await attach(name)
    }

    public func newShell() async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            let name = try await service.newShell()
            shells = try await service.terminals()
            await select(name)
            problem = nil
        } catch let err as FfiError {
            handleError(err)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func closeShell(_ name: String) async {
        guard let service else { return }
        do {
            try await service.terminalClose(name: name)
            if selected == name { detach() }
            shells.removeAll { $0.name == name }
            if selected == name {
                selected = shells.first?.name
                if let next = selected { await attach(next) } else { screen = TerminalScreenState() }
            }
            problem = nil
        } catch let err as FfiError {
            handleError(err)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func sendText(_ text: String) async {
        guard let service, let name = selected, !isReadOnly, !text.isEmpty else { return }
        if ctrlLatched, let chord = TerminalKey.ctrl(text) {
            ctrlLatched = false
            await sendKeys([chord])
            return
        }
        do {
            try await service.terminalInput(name: name, text: text)
            if subscription == nil { await refreshSnapshot(name) }
        } catch let err as FfiError {
            handleError(err)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func sendKeys(_ keys: [String]) async {
        guard let service, let name = selected, !isReadOnly, !keys.isEmpty else { return }
        do {
            try await service.terminalKeys(name: name, keys: keys)
            if subscription == nil { await refreshSnapshot(name) }
        } catch let err as FfiError {
            handleError(err)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func resize(cols: Int, rows: Int) async {
        guard let service, let name = selected, !isReadOnly else { return }
        let c = UInt16(clamping: max(20, cols))
        let r = UInt16(clamping: max(8, rows))
        do {
            try await service.terminalResize(name: name, cols: c, rows: r)
        } catch let err as FfiError {
            handleError(err)
        } catch {}
    }

    public func unlock() async {
        guard let service else { return }
        busy = true
        defer { busy = false }
        do {
            let assertion: Assertion
            if service.serverURL != nil {
                assertion = try await Passkey.prove(
                    using: deviceKey,
                    on: service,
                    reason: "Unlock Shed Terminal",
                    confirm: ownerConfirm)
            } else {
                assertion = Assertion(id: "", client: "", auth: "", sig: "")
            }
            try await service.unlockTerminal(assertion: assertion)
            locked = false
            problem = nil
            await load()
        } catch let err as FfiError {
            handleError(err)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func detach() {
        watch &+= 1
        subscription?.cancel()
        subscription = nil
        watchTask?.cancel()
        watchTask = nil
    }

    private func attach(_ name: String) async {
        detach()
        let current = watch
        await refreshSnapshot(name)
        guard let service, !locked, watch == current else { return }
        let ear = TerminalEar()
        guard let sub = try? service.watchTerminal(name: name, listener: ear) else { return }
        subscription = sub
        watchTask = Task { [weak self] in
            for await event in ear.stream {
                guard !Task.isCancelled, let self, self.hear(event, watch: current) else { return }
            }
        }
    }

    /// Folds one event of watch `id` in; drops it once that watch is superseded. Returns whether to keep listening.
    @discardableResult
    internal func hear(_ event: TerminalHeard, watch id: UInt64) -> Bool {
        guard watch == id else { return false }
        switch event {
        case .update(let update):
            screen.apply(update)
            return true
        case .closed(let err):
            subscription = nil
            watchTask = nil
            if let err { handleError(err) }
            return false
        }
    }

    private func refreshSnapshot(_ name: String) async {
        guard let service else { return }
        do {
            let snap = try await service.terminalScreen(name: name)
            screen.applySnapshot(snap.lines)
        } catch let err as FfiError {
            handleError(err)
        } catch {}
    }

    private func handleError(_ err: FfiError) {
        if case .Http(let status, let text) = err,
            status == 401 || (status == 403 && !text.localizedCaseInsensitiveContains("read-only"))
        {
            detach()
            locked = true
            problem = text.isEmpty ? "Sign in with your passkey to unlock Shed Terminal." : text
        } else {
            problem = err.localizedDescription
        }
    }
}
