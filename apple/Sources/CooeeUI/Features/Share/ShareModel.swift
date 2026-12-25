// Share Extension domain model (`SharedItem`) and `@Observable ShareModel`:
// reads the App Group `GlanceCache` and shared Keychain server, lets the owner pick a persona (recent chats first),
// optionally add a line, and confirms delivery through `CooeeClient` (Rust FFI) before closing.
import CooeeFFI
import Foundation
import Observation

/// One item shared from another app: a web link, or one photo or file.
public enum SharedItem: Sendable, Equatable {
    case link(URL)
    case file(name: String, bytes: Data, photo: Bool)

    /// First line in the share sheet: URL string or file name.
    public var title: String {
        switch self {
        case .link(let url): url.absoluteString
        case .file(let name, _, _): name
        }
    }

    /// Second line in the share sheet: `Link`, or `Photo · 2.4 MB`.
    public var detail: String {
        switch self {
        case .link:
            return "Link"
        case .file(_, let bytes, let photo):
            let size = ByteCountFormatter.string(fromByteCount: Int64(bytes.count), countStyle: .file)
            return "\(photo ? "Photo" : "File") · \(size)"
        }
    }

    /// Produces the outbound message text and attachment list for `CooeeClient`.
    public func message(_ note: String) -> (text: String, files: [Attachment]) {
        let trimmed = note.trimmingCharacters(in: .whitespacesAndNewlines)
        switch self {
        case .link(let url):
            let text = [trimmed, url.absoluteString].filter { !$0.isEmpty }.joined(separator: " ")
            return (text, [])
        case .file(let name, let bytes, _):
            return (trimmed, [Attachment(name: name, data: bytes)])
        }
    }
}

/// `@Observable` state machine for the iOS Share Extension sheet.
@MainActor @Observable
public final class ShareModel {
    public let item: SharedItem
    public private(set) var loaded = false
    public private(set) var server: StoredServer?
    public private(set) var cache: GlanceCache?
    public private(set) var now: UInt64
    public var picked: CachedPersona?
    public var note = ""
    public private(set) var sending = false
    public private(set) var deliveryFailed = false

    @ObservationIgnored private let runtime: SurfaceRuntime
    @ObservationIgnored private let onDone: @MainActor () -> Void
    @ObservationIgnored private let onCancel: @MainActor () -> Void
    @ObservationIgnored private var sendTask: Task<Void, Never>?

    public init(
        item: SharedItem,
        runtime: SurfaceRuntime = .shared,
        now: UInt64 = UInt64(Date.now.timeIntervalSince1970 * 1000),
        onDone: @escaping @MainActor () -> Void = {},
        onCancel: @escaping @MainActor () -> Void = {}
    ) {
        self.item = item
        self.runtime = runtime
        self.now = now
        self.onDone = onDone
        self.onCancel = onCancel
    }

    public var isPaired: Bool { server != nil && !(cache?.personas.isEmpty ?? true) }

    public var recipients: [CachedPersona] { cache?.shareOrder ?? [] }

    public func destination(for persona: CachedPersona) -> CachedGlanceRow? {
        cache?.latest(of: persona.id)
    }

    public func load() {
        server = runtime.server()
        cache = runtime.cached()
        loaded = true
    }

    public func pick(_ persona: CachedPersona) {
        guard !sending else { return }
        picked = persona
        deliveryFailed = false
    }

    public func back() {
        guard !sending else { return }
        picked = nil
        deliveryFailed = false
    }

    public func cancel() {
        sendTask?.cancel()
        sendTask = nil
        sending = false
        onCancel()
    }

    public func send() async {
        guard let persona = picked, let stored = server, !sending else { return }
        sending = true
        deliveryFailed = false
        let target = cache?.latest(of: persona.id)
        let (text, files) = item.message(note)
        let runtime = self.runtime
        let task = Task {
            let service = try runtime.service(for: stored)
            try await SendToThreadIntent.deliver(
                service: service, to: target, personaId: persona.id, agent: persona.agent, text: text, files: files)
        }
        sendTask = Task {
            do {
                try await task.value
                guard !Task.isCancelled else { return }
                self.sending = false
                self.onDone()
            } catch {
                guard !Task.isCancelled else { return }
                self.sending = false
                self.deliveryFailed = true
            }
        }
        await sendTask?.value
    }
}
