import CooeeFFI
import Foundation

/// Why a message from Siri, Shortcuts or a notification didn't go.
public enum SurfaceError: Error, Equatable, CustomLocalizedStringResourceConvertible {
    case unpaired, goneChat, otherBot

    public var localizedStringResource: LocalizedStringResource {
        switch self {
        case .unpaired: "Cooee isn’t connected to a server. Open Cooee to connect it."
        case .goneChat: "That chat isn’t there any more. Nothing was sent."
        case .otherBot: "That chat is with another bot. Nothing was sent."
        }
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
