// Regression tests for issue #53: Bonjour TXT discovery (`NearbyBrowser`), single-prompt passkey approvals &
// terminal unlock (`SettingsModel`, `TerminalModel`, `Passkey`), passkey registration without discarded assertions,
// and macOS ad-hoc Keychain fallback (`DeviceKeychain`).
import CooeeFFI
import CryptoKit
import Darwin
import Foundation
import Network
import Testing

@testable import CooeeUI

// MARK: - NearbyBrowser TXT record parsing

@Test func nearbyBrowserReadsURLAndNameFromTXTRecord() {
    let txt = NWTXTRecord([
        "url": "https://mini.tail1234.ts.net:4747",
        "name": "Mac mini",
    ])
    let mac = NearbyBrowser.mac(from: .bonjour(txt), fallbackName: "Ignored Service Name")
    #expect(mac == NearbyMac(
        id: "https://mini.tail1234.ts.net:4747",
        name: "Mac mini",
        url: "https://mini.tail1234.ts.net:4747"
    ))
}

@Test func nearbyBrowserFallsBackToServiceNameThenHostWhenTXTNameMissing() {
    let txt = NWTXTRecord(["url": "https://studio.tail1234.ts.net:4747"])
    let withService = NearbyBrowser.mac(from: .bonjour(txt), fallbackName: "Mac Studio")
    #expect(withService?.name == "Mac Studio")
    #expect(withService?.url == "https://studio.tail1234.ts.net:4747")

    let hostOnly = NearbyBrowser.mac(from: .bonjour(txt), fallbackName: nil)
    #expect(hostOnly?.name == "studio.tail1234.ts.net")
    #expect(hostOnly?.url == "https://studio.tail1234.ts.net:4747")
}

@Test func nearbyBrowserRejectsMissingOrNonHTTPSURLAndNeverSynthesizesLocal() {
    #expect(NearbyBrowser.mac(from: .none, fallbackName: "Mac Studio") == nil)
    #expect(NearbyBrowser.mac(from: .bonjour(NWTXTRecord(["name": "Mac Studio"])), fallbackName: "Mac Studio") == nil)
    #expect(NearbyBrowser.mac(from: .bonjour(NWTXTRecord(["url": "http://mac.local:4747", "name": "Mac"]))) == nil)
    #expect(NearbyBrowser.mac(from: .bonjour(NWTXTRecord(["url": "https://"]))) == nil)
    #expect(NearbyBrowser.mac(from: .bonjour(NWTXTRecord(["url": "not a url"]))) == nil)
}

@Test func nearbyBrowserDeduplicatesByURL() {
    let a = NearbyMac(id: "https://mini.ts.net:4747", name: "Mac mini", url: "https://mini.ts.net:4747")
    let dup = NearbyMac(id: "https://mini.ts.net:4747", name: "Mac mini", url: "https://mini.ts.net:4747")
    let b = NearbyMac(id: "https://alpha.ts.net:4747", name: "Alpha Mac", url: "https://alpha.ts.net:4747")
    #expect(NearbyBrowser.deduplicated([a, dup, b]) == [b, a])
}

// MARK: - Passkey single-prompt & registration tests over real CooeeClient

private struct StubReq: Sendable {
    let method: String
    let path: String
    let body: Data
}

private final class StubHTTP: @unchecked Sendable {
    private let listenFD: Int32
    let port: UInt16
    private let lock = NSLock()
    private var recorded: [StubReq] = []
    private let handler: @Sendable (StubReq) -> (Int, String)
    private var stopped = false

    init(handler: @escaping @Sendable (StubReq) -> (Int, String)) throws {
        self.handler = handler
        let fd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else { throw POSIXError(.EIO) }
        var one: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, socklen_t(MemoryLayout<Int32>.size))
        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = 0
        addr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
        let bound = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bound == 0, Darwin.listen(fd, 16) == 0 else {
            Darwin.close(fd)
            throw POSIXError(.EADDRINUSE)
        }
        var assigned = sockaddr_in()
        var len = socklen_t(MemoryLayout<sockaddr_in>.size)
        _ = withUnsafeMutablePointer(to: &assigned) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.getsockname(fd, $0, &len) }
        }
        listenFD = fd
        port = UInt16(bigEndian: assigned.sin_port)
        Thread.detachNewThread { [weak self] in self?.serve() }
    }

    var baseURL: String { "http://127.0.0.1:\(port)" }
    var requests: [StubReq] { lock.withLock { recorded } }

    func stop() {
        lock.withLock { stopped = true }
        Darwin.shutdown(listenFD, SHUT_RDWR)
        Darwin.close(listenFD)
    }

    private func serve() {
        while true {
            let clientFD = Darwin.accept(listenFD, nil, nil)
            if clientFD < 0 {
                if lock.withLock({ stopped }) { return }
                continue
            }
            handle(clientFD)
            Darwin.close(clientFD)
        }
    }

    private func handle(_ fd: Int32) {
        guard let req = readRequest(fd) else { return }
        lock.withLock { recorded.append(req) }
        let (status, body) = handler(req)
        let bytes = Data(body.utf8)
        let header =
            "HTTP/1.1 \(status) OK\r\n"
            + "Content-Type: application/json\r\n"
            + "cooee-error: 1\r\n"
            + "Content-Length: \(bytes.count)\r\n"
            + "Connection: close\r\n\r\n"
        var response = Data(header.utf8)
        response.append(bytes)
        response.withUnsafeBytes { ptr in
            guard let base = ptr.baseAddress else { return }
            var sent = 0
            while sent < response.count {
                let n = Darwin.send(fd, base.advanced(by: sent), response.count - sent, 0)
                if n <= 0 { break }
                sent += n
            }
        }
    }

    private func readRequest(_ fd: Int32) -> StubReq? {
        var buffer = Data()
        var chunk = [UInt8](repeating: 0, count: 4096)
        var headerEnd: Range<Data.Index>?
        var contentLength = 0
        while true {
            let n = Darwin.recv(fd, &chunk, chunk.count, 0)
            if n <= 0 { break }
            buffer.append(chunk, count: n)
            if headerEnd == nil, let range = buffer.range(of: Data("\r\n\r\n".utf8)) {
                headerEnd = range
                let head = String(decoding: buffer[..<range.lowerBound], as: UTF8.self)
                for line in head.split(separator: "\r\n") where line.lowercased().hasPrefix("content-length:") {
                    contentLength = Int(line.split(separator: ":").dropFirst().joined().trimmingCharacters(in: .whitespaces)) ?? 0
                }
            }
            if let end = headerEnd, buffer.count - end.upperBound >= contentLength { break }
        }
        guard let end = headerEnd else { return nil }
        let head = String(decoding: buffer[..<end.lowerBound], as: UTF8.self)
        let parts = head.split(separator: "\r\n").first?.split(separator: " ") ?? []
        guard parts.count >= 2 else { return nil }
        let body = Data(buffer[end.upperBound..<min(buffer.count, end.upperBound + contentLength)])
        return StubReq(method: String(parts[0]), path: String(parts[1]), body: body)
    }
}

private final class Counter: @unchecked Sendable {
    private let lock = NSLock()
    private var _count = 0
    private var _reasons: [String] = []

    var count: Int { lock.withLock { _count } }
    var reasons: [String] { lock.withLock { _reasons } }

    func bump(_ reason: String? = nil) {
        lock.withLock {
            _count += 1
            if let reason { _reasons.append(reason) }
        }
    }
}

private final class PasskeyStoreStub: @unchecked Sendable {
    private let lock = NSLock()
    private var seq = 0
    private var ids: [String] = []

    func nextChallenge() -> (String, [String]) {
        lock.withLock {
            seq += 1
            return ("ch-\(seq)", ids)
        }
    }

    func register(_ id: String) {
        lock.withLock {
            if !ids.contains(id) { ids.append(id) }
        }
    }
}

private func makePasskeyStubServer(_ store: PasskeyStoreStub) throws -> StubHTTP {
    try StubHTTP { req in
        switch (req.method, req.path) {
        case ("POST", "/api/v1/passkey/challenge"):
            let (ch, ids) = store.nextChallenge()
            let quoted = ids.map { "\"\($0)\"" }.joined(separator: ",")
            return (200, #"{"challenge":"\#(ch)","ids":[\#(quoted)]}"#)
        case ("POST", "/api/v1/passkeys"):
            if let obj = try? JSONDecoder().decode([String: String].self, from: req.body), let id = obj["id"] {
                store.register(id)
            }
            return (200, #"{"text":"passkey saved"}"#)
        case ("GET", "/api/v1/passkeys"):
            return (200, "[]")
        case ("GET", "/api/v1/devices"):
            return (200, "[]")
        case ("GET", "/api/v1/pair/asks"):
            return (200, "[]")
        case ("POST", "/api/v1/pair/answer"):
            return (200, "null")
        case ("POST", "/api/v1/terminals/unlock"):
            return (200, "null")
        case ("GET", "/api/v1/terminals"):
            return (200, "[]")
        default:
            return (404, "not found")
        }
    }
}

@MainActor @Test func settingsApproveAskDoesNotDoublePromptWhenKeyVerifiesPresence() async throws {
    let signing = P256.Signing.PrivateKey()
    let signCount = Counter()
    let confirmCount = Counter()
    let deviceKey = DeviceKey(point: signing.publicKey.x963Representation, verifiesPresence: true) {
        signCount.bump()
        return try signing.signature(for: $0).derRepresentation
    }
    let store = PasskeyStoreStub()
    let server = try makePasskeyStubServer(store)
    defer { server.stop() }

    let client = try CooeeClient(server: Server(url: server.baseURL, token: "tok"), device: "Mac", retryMs: 100)
    let settings = SettingsModel(
        service: client,
        deviceKey: { _ in deviceKey },
        ownerConfirm: { reason in
            confirmCount.bump(reason)
            return true
        }
    )

    let ask = PairAskInfo(id: "ask-1", word: "maple", label: "iPhone", at: 1)
    await settings.approveAsk(ask)

    #expect(settings.problem == nil)
    #expect(confirmCount.count == 0)
    #expect(signCount.count == 1)
    let answers = server.requests.filter { $0.path == "/api/v1/pair/answer" }
    #expect(answers.count == 1)
    let body = try JSONSerialization.jsonObject(with: answers[0].body) as? [String: Any]
    #expect(body?["passkey"] != nil)
}

@MainActor @Test func settingsApproveAskPromptsOnceForMacOSFallbackKeyAndHonorsCancel() async throws {
    let signing = P256.Signing.PrivateKey()
    let signCount = Counter()
    let confirmCount = Counter()
    let deviceKey = DeviceKey(point: signing.publicKey.x963Representation, verifiesPresence: false) {
        signCount.bump()
        return try signing.signature(for: $0).derRepresentation
    }
    let store = PasskeyStoreStub()
    let server = try makePasskeyStubServer(store)
    defer { server.stop() }

    let client = try CooeeClient(server: Server(url: server.baseURL, token: "tok"), device: "Mac", retryMs: 100)
    let ask = PairAskInfo(id: "ask-2", word: "cedar", label: "iPad", at: 1)

    let cancelling = SettingsModel(
        service: client,
        deviceKey: { _ in deviceKey },
        ownerConfirm: { reason in
            confirmCount.bump(reason)
            return false
        }
    )
    await cancelling.approveAsk(ask)
    #expect(confirmCount.count == 1)
    #expect(signCount.count == 0)
    #expect(cancelling.problem == PasskeyError.notConfirmed.errorDescription)
    #expect(server.requests.filter { $0.path == "/api/v1/pair/answer" }.isEmpty)

    let approving = SettingsModel(
        service: client,
        deviceKey: { _ in deviceKey },
        ownerConfirm: { reason in
            confirmCount.bump(reason)
            return true
        }
    )
    await approving.approveAsk(ask)
    #expect(approving.problem == nil)
    #expect(confirmCount.count == 2)
    #expect(confirmCount.reasons.last == "Approve pairing for iPad")
    #expect(signCount.count == 1)
    #expect(server.requests.filter { $0.path == "/api/v1/pair/answer" }.count == 1)
}

@MainActor @Test func registerThisPasskeyRegistersWithoutSigningOrDiscardingAssertion() async throws {
    let signing = P256.Signing.PrivateKey()
    let signCount = Counter()
    let confirmCount = Counter()
    let deviceKey = DeviceKey(point: signing.publicKey.x963Representation, verifiesPresence: true) {
        signCount.bump()
        return try signing.signature(for: $0).derRepresentation
    }
    let store = PasskeyStoreStub()
    let server = try makePasskeyStubServer(store)
    defer { server.stop() }

    let client = try CooeeClient(server: Server(url: server.baseURL, token: "tok"), device: "Mac", retryMs: 100)
    let settings = SettingsModel(
        service: client,
        deviceKey: { _ in deviceKey },
        ownerConfirm: { reason in
            confirmCount.bump(reason)
            return true
        }
    )

    await settings.registerThisPasskey()
    #expect(settings.problem == nil)
    #expect(confirmCount.count == 1)
    #expect(signCount.count == 0)
    #expect(server.requests.filter { $0.path == "/api/v1/passkey/challenge" }.count == 1)
    #expect(server.requests.filter { $0.method == "POST" && $0.path == "/api/v1/passkeys" }.count == 1)

    // Second registration when already registered should neither re-post nor sign.
    await settings.registerThisPasskey()
    #expect(settings.problem == nil)
    #expect(confirmCount.count == 2)
    #expect(signCount.count == 0)
    #expect(server.requests.filter { $0.method == "POST" && $0.path == "/api/v1/passkeys" }.count == 1)
}

@MainActor @Test func terminalUnlockDoesNotDoublePromptAndPromptsOnceForMacOSFallback() async throws {
    let signing = P256.Signing.PrivateKey()
    let signCount = Counter()
    let confirmCount = Counter()
    let store = PasskeyStoreStub()
    let server = try makePasskeyStubServer(store)
    defer { server.stop() }

    let client = try CooeeClient(server: Server(url: server.baseURL, token: "tok"), device: "Mac", retryMs: 100)

    let enclaveKey = DeviceKey(point: signing.publicKey.x963Representation, verifiesPresence: true) {
        signCount.bump()
        return try signing.signature(for: $0).derRepresentation
    }
    let termEnclave = TerminalModel(
        service: client,
        deviceKey: { _ in enclaveKey },
        ownerConfirm: { reason in
            confirmCount.bump(reason)
            return true
        }
    )
    termEnclave.locked = true
    await termEnclave.unlock()
    #expect(!termEnclave.locked)
    #expect(termEnclave.problem == nil)
    #expect(confirmCount.count == 0)
    #expect(signCount.count == 1)

    let fallbackKey = DeviceKey(point: signing.publicKey.x963Representation, verifiesPresence: false) {
        signCount.bump()
        return try signing.signature(for: $0).derRepresentation
    }
    let termFallback = TerminalModel(
        service: client,
        deviceKey: { _ in fallbackKey },
        ownerConfirm: { reason in
            confirmCount.bump(reason)
            return true
        }
    )
    termFallback.locked = true
    await termFallback.unlock()
    #expect(!termFallback.locked)
    #expect(termFallback.problem == nil)
    #expect(confirmCount.count == 1)
    #expect(confirmCount.reasons == ["Unlock Shed Terminal"])
    #expect(signCount.count == 2)
    #expect(server.requests.filter { $0.path == "/api/v1/terminals/unlock" }.count == 2)
}

#if os(macOS)
    @Test func macOSAdHocDeviceKeychainCreatesAndSignsWithoutEntitlementError() throws {
        let server = try #require(URL(string: "https://cooee-test-\(UUID().uuidString).invalid:4747"))
        let keychain = DeviceKeychain(server: server)
        defer { keychain.delete() }

        let key = try keychain.key()
        let again = try keychain.key()
        #expect(key.id == again.id)
        #expect(key.point == again.point)

        let payload = Data("cooee-passkey-test".utf8)
        let der = try key.sign(payload)
        let pub = try P256.Signing.PublicKey(x963Representation: key.point)
        let sig = try P256.Signing.ECDSASignature(derRepresentation: der)
        #expect(pub.isValidSignature(sig, for: payload))
    }
#endif
