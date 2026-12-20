// The Rust stream's listener: each callback goes into an `AsyncStream`, so a model hears them in order on the main
// actor.
import CooeeFFI
import Foundation

/// What a stream said.
public enum Heard: Sendable {
    case event(StreamEvent)
    case connection(ConnectionState)
    case end(FfiError?)
}

internal final class Ear: EventListener, @unchecked Sendable {
    internal let stream: AsyncStream<Heard>
    private let feed: AsyncStream<Heard>.Continuation

    internal init() {
        (stream, feed) = AsyncStream.makeStream(of: Heard.self)
    }

    internal func onEvent(event: StreamEvent) { feed.yield(.event(event)) }
    internal func onConnection(state: ConnectionState) { feed.yield(.connection(state)) }
    internal func onEnd(error: FfiError?) {
        feed.yield(.end(error))
        feed.finish()
    }
}
