import Foundation

/// Deep-link targets routed from Widgets, Live Activities, App Intents, Notifications, and OAuth callbacks.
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
