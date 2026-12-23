// Native surface service protocol, deep-link routing (`cooee://thread/<id>`, `cooee://start/<persona>`,
// `cooee://call/<persona>`), and APNs notification payload & inline answer parsing.
import CooeeFFI
import Foundation
import UserNotifications

/// Wave 9 surface & push endpoints on the Rust client (`CooeeClient` conforms via UniFFI).
public protocol SurfaceService: ChatService {
    func glance() async throws -> GlanceOverview
    func island(present: Bool) async throws -> GlanceOverview
    func registerApns(token: String, env: ApnsEnvironment?) async throws -> String
    func unregisterApns(token: String, env: ApnsEnvironment?) async throws -> String
    func registerActivity(token: String, activity: String?, env: ApnsEnvironment?) async throws -> String
    func pushEndpoints() async throws -> [String]
    func pushTest() async throws -> String
}

extension CooeeClient: SurfaceService {}

/// Deep-link targets routed from Widgets, Live Activities, App Intents, Notifications, OAuth callbacks, and the Mac Notch Island.
public enum SurfaceRoute: Sendable, Equatable {
    case thread(String)
    case start(String)
    case call(String)
    case connector(flow: String)

    private static let idAllowed = CharacterSet.urlPathAllowed.subtracting(CharacterSet(charactersIn: "/"))
    private static let queryAllowed = CharacterSet.urlQueryAllowed.subtracting(CharacterSet(charactersIn: "&=+"))

    /// Extracts the `flow` id from a `cooee://connector?flow=<id>` OAuth callback URL.
    public static func connectorFlow(from url: URL) -> String? {
        guard url.scheme == "cooee", url.host() == "connector",
            let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
            let flow = items.first(where: { $0.name == "flow" })?.value,
            !flow.isEmpty
        else { return nil }
        return flow
    }

    public static func parse(_ url: URL) -> SurfaceRoute? {
        guard url.scheme == "cooee", let host = url.host() else { return nil }
        if host == "connector" {
            return connectorFlow(from: url).map { .connector(flow: $0) }
        }
        let rawPath = url.path(percentEncoded: true)
        guard rawPath.hasPrefix("/") else { return nil }
        let encoded = String(rawPath.dropFirst())
        guard !encoded.isEmpty, let id = encoded.removingPercentEncoding, !id.isEmpty else { return nil }
        switch host {
        case "thread": return .thread(id)
        case "start": return .start(id)
        case "call": return .call(id)
        default: return nil
        }
    }

    public var url: URL {
        switch self {
        case .connector(let flow):
            let encoded = flow.addingPercentEncoding(withAllowedCharacters: Self.queryAllowed) ?? flow
            return URL(string: "cooee://connector?flow=\(encoded)") ?? URL(filePath: "/")
        case .thread(let id):
            let encoded = id.addingPercentEncoding(withAllowedCharacters: Self.idAllowed) ?? id
            return URL(string: "cooee://thread/\(encoded)") ?? URL(filePath: "/")
        case .start(let id):
            let encoded = id.addingPercentEncoding(withAllowedCharacters: Self.idAllowed) ?? id
            return URL(string: "cooee://start/\(encoded)") ?? URL(filePath: "/")
        case .call(let id):
            let encoded = id.addingPercentEncoding(withAllowedCharacters: Self.idAllowed) ?? id
            return URL(string: "cooee://call/\(encoded)") ?? URL(filePath: "/")
        }
    }
}

/// Process-wide route dispatcher delivering intent, widget, and notification activations into `AppModel`.
@MainActor
public enum SurfaceRouter {
    private static var continuation: AsyncStream<SurfaceRoute>.Continuation?
    private static var pending: [SurfaceRoute] = []

    public static func stream() -> AsyncStream<SurfaceRoute> {
        let (stream, cont) = AsyncStream.makeStream(of: SurfaceRoute.self)
        continuation = cont
        for route in pending { cont.yield(route) }
        pending = []
        return stream
    }

    public static func open(_ route: SurfaceRoute) {
        if let continuation {
            continuation.yield(route)
        } else {
            pending.append(route)
        }
    }

    public static func open(_ url: URL) {
        guard let route = SurfaceRoute.parse(url) else { return }
        open(route)
    }

    internal static func resetForTests() {
        continuation?.finish()
        continuation = nil
        pending = []
    }
}

/// An inline notification action tapped on an APNs banner (`approval` or `reply` categories).
public struct PushAnswer: Sendable, Equatable {
    public enum Action: Sendable, Equatable {
        case allow
        case deny
        case say(String)
        case reply(String)
    }

    public let thread: String
    public let item: UInt64?
    public let action: Action

    public init?(action identifier: String, thread: String, item: UInt64?, text: String?) {
        guard !thread.isEmpty else { return nil }
        self.thread = thread
        self.item = item
        switch identifier {
        case "allow":
            guard item != nil else { return nil }
            self.action = .allow
        case "deny":
            guard item != nil else { return nil }
            self.action = .deny
        case "say":
            let trimmed = (text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard item != nil, !trimmed.isEmpty else { return nil }
            self.action = .say(trimmed)
        case "reply":
            let trimmed = (text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return nil }
            self.action = .reply(trimmed)
        default:
            return nil
        }
    }
}

/// Extracts server APNs fields (`aps.thread-id` -> `content.threadIdentifier`, `userInfo["item"]`)
/// and resolves notification tap, inline action, and foreground banner presentation decisions.
public struct PushPayload: Sendable, Equatable {
    public enum Resolution: Sendable, Equatable {
        case openThread(String)
        case answer(PushAnswer)
    }

    public let thread: String
    public let item: UInt64?

    public init?(content: UNNotificationContent) {
        guard !content.threadIdentifier.isEmpty else { return nil }
        self.thread = content.threadIdentifier
        self.item = Self.parseItem(content.userInfo["item"])
    }

    /// Suppresses foreground banners for the thread currently open on screen.
    public static func presentationOptions(
        for content: UNNotificationContent, activeThread: String?
    ) -> UNNotificationPresentationOptions {
        presentationOptions(for: PushPayload(content: content), activeThread: activeThread)
    }

    public static func presentationOptions(
        for payload: PushPayload?, activeThread: String?
    ) -> UNNotificationPresentationOptions {
        if let thread = payload?.thread, thread == activeThread {
            return []
        }
        return [.banner, .list, .sound]
    }

    /// Resolves a notification response (`actionIdentifier`, `content`, optional reply text) into a route or answer.
    public static func resolve(
        actionIdentifier: String, content: UNNotificationContent, replyText: String?
    ) -> Resolution? {
        guard let payload = PushPayload(content: content) else { return nil }
        if actionIdentifier == UNNotificationDefaultActionIdentifier {
            return .openThread(payload.thread)
        }
        if let answer = PushAnswer(
            action: actionIdentifier,
            thread: payload.thread,
            item: payload.item,
            text: replyText
        ) {
            return .answer(answer)
        }
        return nil
    }

    private static func parseItem(_ raw: Any?) -> UInt64? {
        if let value = raw as? UInt64 { return value }
        if let value = raw as? Int, value >= 0 { return UInt64(value) }
        if let num = raw as? NSNumber,
            CFGetTypeID(num) != CFBooleanGetTypeID(),
            num.int64Value >= 0
        {
            return num.uint64Value
        }
        if let str = raw as? String { return UInt64(str) }
        return nil
    }
}

/// Injectable cache & client factory for App Intents and the Share Extension so tests run without Keychain or network.
public final class SurfaceRuntime: @unchecked Sendable {
    public static let shared = SurfaceRuntime()

    private let lock = NSLock()
    private var _loadCache: @Sendable () -> GlanceCache? = { GlanceCache.readShared() }
    private var _loadServer: @Sendable () -> StoredServer? = { ServerKeychain().load() }
    private var _makeService: @Sendable (StoredServer) throws -> ChatService = { stored in
        #if os(macOS)
            let device = "Mac"
        #else
            let device = "iPhone"
        #endif
        return try CooeeClient(
            server: Server(url: stored.url, token: stored.token), device: device, retryMs: 2000)
    }

    public func cached() -> GlanceCache? { lock.withLock { _loadCache }() }
    public func server() -> StoredServer? { lock.withLock { _loadServer }() }
    public func service(for stored: StoredServer) throws -> ChatService {
        try lock.withLock { _makeService }(stored)
    }

    public func configure(
        cache: (@Sendable () -> GlanceCache?)? = nil,
        server: (@Sendable () -> StoredServer?)? = nil,
        service: (@Sendable (StoredServer) throws -> ChatService)? = nil
    ) {
        lock.withLock {
            if let cache { _loadCache = cache }
            if let server { _loadServer = server }
            if let service { _makeService = service }
        }
    }

    public func reset() {
        lock.withLock {
            _loadCache = { GlanceCache.readShared() }
            _loadServer = { ServerKeychain().load() }
            _makeService = { stored in
                #if os(macOS)
                    let device = "Mac"
                #else
                    let device = "iPhone"
                #endif
                return try CooeeClient(
                    server: Server(url: stored.url, token: stored.token), device: device, retryMs: 2000)
            }
        }
    }
}
