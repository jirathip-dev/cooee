// End-to-end tests proving Face ID card approvals over the real `CooeeClient` (UniFFI -> HTTP): registers the
// device's P-256 key once on `/passkeys`, signs each fresh `/passkey/challenge`, and posts a cryptographically valid
// WebAuthn `Assertion` in `/threads/{id}/approve`.
import CooeeFFI
import CryptoKit
import Darwin
import Foundation
import Testing

@testable import CooeeUI

private struct RecordedRequest: Sendable {
    let method: String
    let path: String
    let body: Data
}

/// Tiny single-threaded localhost HTTP/1.1 stub server so Swift tests exercise the real `CooeeClient` over HTTP.
private final class LocalStubServer: @unchecked Sendable {
    private let listenFD: Int32
    let port: UInt16
    private let lock = NSLock()
    private var recorded: [RecordedRequest] = []
    private let handler: @Sendable (RecordedRequest) -> (status: Int, body: String)
    private var stopped = false

    init(handler: @escaping @Sendable (RecordedRequest) -> (status: Int, body: String)) throws {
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
        self.listenFD = fd
        self.port = UInt16(bigEndian: assigned.sin_port)
        Thread.detachNewThread { [weak self] in self?.serve() }
    }

    var baseURL: String { "http://127.0.0.1:\(port)" }

    var requests: [RecordedRequest] { lock.withLock { recorded } }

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
        let reason = status == 200 ? "OK" : "Forbidden"
        let header =
            "HTTP/1.1 \(status) \(reason)\r\n"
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

    private func readRequest(_ fd: Int32) -> RecordedRequest? {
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
        return RecordedRequest(method: String(parts[0]), path: String(parts[1]), body: body)
    }
}

private struct ApprovePayload: Decodable {
    let item: UInt64
    let option: String
    let value: String?
    let passkey: PasskeyPayload?
}

private struct PasskeyPayload: Decodable {
    let id: String
    let client: String
    let auth: String
    let sig: String
}

private func decodeBase64URL(_ text: String) -> Data {
    let std = text.replacing("-", with: "+").replacing("_", with: "/")
    let padded = std.padding(toLength: (std.count + 3) / 4 * 4, withPad: "=", startingAt: 0)
    return Data(base64Encoded: padded) ?? Data()
}

private final class PasskeyStubState: @unchecked Sendable {
    private let lock = NSLock()
    private var challenges = ["c1", "c2", "c3"]
    private var registeredIds: [String] = []

    func nextChallenge() -> (String, [String]) {
        lock.withLock {
            let next = challenges.isEmpty ? "cx" : challenges.removeFirst()
            return (next, registeredIds)
        }
    }

    func register(_ id: String) {
        lock.withLock { registeredIds.append(id) }
    }
}

@MainActor @Test func faceIdCardAnswerRegistersKeyOnceAndPostsSignedAssertionOverRealClient() async throws {
    let signing = P256.Signing.PrivateKey()
    let deviceKey = DeviceKey(point: signing.publicKey.x963Representation) {
        try signing.signature(for: $0).derRepresentation
    }
    let state = PasskeyStubState()

    let server = try LocalStubServer { req in
        switch req.path {
        case "/api/v1/passkey/challenge":
            let (challenge, ids) = state.nextChallenge()
            let quoted = ids.map { "\"\($0)\"" }.joined(separator: ",")
            return (200, #"{"challenge":"\#(challenge)","ids":[\#(quoted)]}"#)
        case "/api/v1/passkeys":
            if let obj = try? JSONDecoder().decode([String: String].self, from: req.body), let id = obj["id"] {
                state.register(id)
            }
            return (200, #"{"text":"passkey saved"}"#)
        case "/api/v1/threads/t-researcher/approve":
            guard let payload = try? JSONDecoder().decode(ApprovePayload.self, from: req.body) else {
                return (400, "bad approve body")
            }
            if payload.option == "approve", payload.passkey == nil {
                return (403, "Approving this needs Face ID.")
            }
            return (200, "null")
        default:
            return (404, "not found")
        }
    }
    defer { server.stop() }

    let client = try CooeeClient(server: Server(url: server.baseURL, token: "tok"), device: "Mac", retryMs: 100)
    let chat = ChatModel(id: "t-researcher", title: "Researcher", persona: Fixtures.researcher, service: client) { _ in
        deviceKey
    }

    let run = Fixtures.ask(
        .run, 5, "Install deps", "uv pip install -r requirements.txt",
        [Fixtures.option("approve", "Approve", "allow_once", faceId: true)])
    let secret = Fixtures.ask(
        .secret, 4, "EDGAR_API_KEY", "EDGAR_API_KEY",
        [Fixtures.option("approve", "Send", "allow_once", faceId: true)])
    let plain = Fixtures.ask(
        .approval, 2, "Allow?", "fetch",
        [Fixtures.option("allow", "Allow once", "allow_once", faceId: false)])

    await chat.answer(run, run.options[0])
    #expect(chat.problem == nil)
    await chat.answer(secret, secret.options[0], value: "s3cret")
    #expect(chat.problem == nil)
    await chat.answer(plain, plain.options[0])
    #expect(chat.problem == nil)

    let registrations = server.requests.filter { $0.path == "/api/v1/passkeys" }
    #expect(registrations.count == 1)
    let regJSON = try JSONDecoder().decode([String: String].self, from: registrations[0].body)
    #expect(regJSON["id"] == deviceKey.id)
    #expect(decodeBase64URL(regJSON["key"] ?? "").suffix(65) == signing.publicKey.x963Representation)

    let approvals = try server.requests
        .filter { $0.path == "/api/v1/threads/t-researcher/approve" }
        .map { try JSONDecoder().decode(ApprovePayload.self, from: $0.body) }
    #expect(approvals.count == 3)
    #expect(approvals[0].item == 5 && approvals[1].item == 4 && approvals[1].value == "s3cret")
    #expect(approvals[2].item == 2 && approvals[2].passkey == nil)

    let expectedOrigin = "http://127.0.0.1:\(server.port)"
    for (approval, expectedChallenge) in zip([approvals[0], approvals[1]], ["c2", "c3"]) {
        let proof = try #require(approval.passkey)
        #expect(proof.id == deviceKey.id)
        let clientBytes = decodeBase64URL(proof.client)
        let clientObj = try JSONDecoder().decode([String: String].self, from: clientBytes)
        #expect(clientObj == ["type": "webauthn.get", "challenge": expectedChallenge, "origin": expectedOrigin])
        let authBytes = decodeBase64URL(proof.auth)
        #expect(authBytes == Data(SHA256.hash(data: Data("127.0.0.1".utf8))) + [0x05, 0, 0, 0, 0])
        let sig = try P256.Signing.ECDSASignature(derRepresentation: decodeBase64URL(proof.sig))
        #expect(signing.publicKey.isValidSignature(sig, for: authBytes + Data(SHA256.hash(data: clientBytes))))
    }
}

@MainActor @Test func cancelledFaceIdDoesNotPostApproveAndSurfacesError() async throws {
    let server = try LocalStubServer { req in
        if req.path == "/api/v1/passkey/challenge" {
            return (200, #"{"challenge":"c1","ids":["any"]}"#)
        }
        return (200, "null")
    }
    defer { server.stop() }

    let client = try CooeeClient(server: Server(url: server.baseURL, token: "tok"), device: "Mac", retryMs: 100)
    let chat = ChatModel(id: "t-researcher", title: "Researcher", persona: nil, service: client) { _ in
        throw PasskeyError.notConfirmed
    }
    let run = Fixtures.ask(.run, 5, "Run", "ls", [Fixtures.option("approve", "Approve", "allow_once", faceId: true)])
    await chat.answer(run, run.options[0])
    #expect(chat.problem == PasskeyError.notConfirmed.errorDescription)
    #expect(server.requests.filter { $0.path.hasSuffix("/approve") }.isEmpty)
}
