// Swift <-> Rust round-trips through the generated bindings, and the birds drawn by the Rust renderer.
import CooeeFFI
import Foundation
import QuartzCore
import Testing

@Test func theBindingsCameFromThisBuild() {
    #expect(!ffiVersion().isEmpty)
}

@Test func anEventComesBackTypedAndAnUnknownOneIsSkipped() throws {
    #expect(try parseStreamEvent(name: "text", data: #"{"text":"hi"}"#) == .text(text: "hi"))
    #expect(try parseStreamEvent(name: "hello", data: "{}") == nil)
    #expect(throws: FfiError.self) { try parseStreamEvent(name: "text", data: "[1]") }
}

@Test func theDecoderKeepsTheCursorAcrossChunks() throws {
    let decoder = SseDecoder(lastId: "")
    #expect(decoder.feed(chunk: Data("id: 4\nevent: chan".utf8)).isEmpty)
    #expect(decoder.feed(chunk: Data("ged\ndata: {}\n\n".utf8)) == [.changed])
    #expect(decoder.lastId() == "4")
}

@Test func aClientKeepsItsServerAndRefusesABadURL() throws {
    #expect(throws: FfiError.self) {
        try CooeeClient(server: Server(url: "ftp://mac", token: nil), device: "Mac", retryMs: 10)
    }
    let client = try CooeeClient(server: Server(url: "http://127.0.0.1:1/", token: "t"), device: "Mac", retryMs: 10)
    #expect(client.server() == Server(url: "http://127.0.0.1:1", token: "t"))
    client.setToken(token: nil)
    #expect(client.server().token == nil)
}

@Test func thePairLinkIsAServerTheClientTakesAndACode() throws {
    let target = try #require(pairTarget(typed: " https://mac.example:4747/pair?code=730518 "))
    #expect(target == PairTarget(url: "https://mac.example:4747", code: "730518"))
    _ = try CooeeClient(server: Server(url: target.url, token: nil), device: "Mac", retryMs: 10)
    #expect(pairTarget(typed: "  ") == nil)
}

@Test func anAsyncCallThrowsTheNetworkError() async throws {
    let client = try CooeeClient(server: Server(url: "http://127.0.0.1:1", token: nil), device: "Mac", retryMs: 10)
    await #expect(throws: FfiError.self) { try await client.health() }
}

@Test func aFailedCallSaysItsOwnWords() {
    let words: [(any Error, String)] = [
        (FfiError.Http(status: 400, text: "BAD_DATE: Pick a time later than now."), "BAD_DATE: Pick a time later than now."),
        (FfiError.Http(status: 502, text: ""), "The server answered 502."),
        (FfiError.Network(why: "No route to the Mac.", offline: true), "No route to the Mac."),
        (FfiError.BadUrl(url: "ftp://mac"), "bad URL ftp://mac"),
    ]
    for (error, said) in words { #expect(error.localizedDescription == said) }
}

/// A Swift listener the Rust stream calls back.
final class Ear: EventListener, @unchecked Sendable {
    private let lock = NSLock()
    private var states: [ConnectionState] = []
    private var waiter: CheckedContinuation<ConnectionState, Never>?

    func onEvent(event: StreamEvent) {}
    func onConnection(state: ConnectionState) {
        let next: CheckedContinuation<ConnectionState, Never>? = lock.withLock {
            states.append(state)
            let w = waiter
            waiter = nil
            return w
        }
        next?.resume(returning: state)
    }
    func onEnd(error: FfiError?) {}

    func firstConnection() async -> ConnectionState {
        await withCheckedContinuation { continuation in
            let existing: ConnectionState? = lock.withLock {
                if let first = states.first { return first }
                waiter = continuation
                return nil
            }
            if let existing { continuation.resume(returning: existing) }
        }
    }
}

@Test func aStreamCallsTheSwiftListenerBack() async throws {
    let client = try CooeeClient(server: Server(url: "http://127.0.0.1:1", token: nil), device: "Mac", retryMs: 10)
    let ear = Ear()
    let subscription = try client.events(threadId: "t1", since: "", listener: ear)
    let first = await ear.firstConnection()
    subscription.cancel()
    #expect(first == .reconnecting)
}

let galah = StageFrame(species: .galah, colorway: 0, mood: .idle, elapsedSecs: 0.5, audioLevel: 0, dark: false)

#if targetEnvironment(simulator)
// wgpu 31's Metal backend aborts in the Simulator, so the birds refuse there with an error instead of crashing.
@Test func theBirdsRefuseTheSimulatorWithoutCrashing() async throws {
    await #expect(throws: FfiError.self) { try await BirdOffscreen(maxSide: 256) }
    let layer = CAMetalLayer()
    let address = UInt64(UInt(bitPattern: Unmanaged.passUnretained(layer).toOpaque()))
    #expect(throws: FfiError.self) { try BirdStage(layer: address, width: 64, height: 64) }
}
#else
@Test func aBirdIsDrawnOffscreenNoLargerThanItWasOpenedFor() async throws {
    let birds = try await BirdOffscreen(maxSide: 256)
    let image = try await birds.bird(frame: galah, width: 96, height: 64)
    #expect(image.width == 96 && image.height == 64 && image.rgba.count == 96 * 64 * 4)
    #expect(stride(from: 3, to: image.rgba.count, by: 4).contains { image.rgba[$0] > 0 })
    await #expect(throws: FfiError.self) { try await birds.bird(frame: galah, width: 257, height: 64) }
}

@Test func aBirdIsDrawnOnACAMetalLayer() throws {
    let layer = CAMetalLayer()
    layer.drawableSize = CGSize(width: 64, height: 64)
    let address = UInt64(UInt(bitPattern: Unmanaged.passUnretained(layer).toOpaque()))
    let stage = try BirdStage(layer: address, width: 64, height: 64)
    #expect(stage.size() == [64, 64])
    #expect(stage.draw(frame: galah))
    stage.resize(width: 32, height: 48)
    #expect(stage.size() == [32, 48])
    #expect(stage.drawWaveform(frame: galah, scale: 2))
}
#endif
