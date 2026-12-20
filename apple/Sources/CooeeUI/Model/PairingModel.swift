// Pairing flow state (`@Observable`): Scan QR / paste link (`pairTarget`), Nearby Bonjour Macs, manual address +
// 6-digit code (`CooeeClient.pair`), or check-word request/claim polling (`pairRequest` / `pairClaim`).
import CooeeFFI
import Foundation
import Observation

public enum PairStep: Equatable, Sendable {
    case choose
    case code(url: String, prefilled: String)
    case waiting(url: String, word: String, claim: String)
    case paired(url: String, token: String)
}

public protocol PairingTransport: Sendable {
    func pair(url: String, code: String, device: String) async throws -> PairResult
    func pairRequest(url: String, device: String) async throws -> PairAsked
    func pairClaim(url: String, claim: String, device: String) async throws -> ClaimResult
    func pairCancel(url: String, claim: String, device: String) async throws
}

public struct LivePairingTransport: PairingTransport {
    public init() {}

    private func client(url: String, device: String) throws -> CooeeClient {
        try CooeeClient(server: Server(url: url, token: nil), device: device, retryMs: 2000)
    }

    public func pair(url: String, code: String, device: String) async throws -> PairResult {
        try await client(url: url, device: device).pair(code: code)
    }

    public func pairRequest(url: String, device: String) async throws -> PairAsked {
        try await client(url: url, device: device).pairRequest()
    }

    public func pairClaim(url: String, claim: String, device: String) async throws -> ClaimResult {
        try await client(url: url, device: device).pairClaim(claim: claim)
    }

    public func pairCancel(url: String, claim: String, device: String) async throws {
        _ = try await client(url: url, device: device).pairCancel(claim: claim)
    }
}

@MainActor @Observable
public final class PairingModel {
    public var step: PairStep = .choose
    public var address = ""
    public var code = ""
    public var busy = false
    public var problem: String?
    public let nearby = NearbyBrowser()

    @ObservationIgnored private let device: String
    @ObservationIgnored private let transport: PairingTransport
    @ObservationIgnored private let onPaired: (String, String) -> Void
    @ObservationIgnored private var pollTask: Task<Void, Never>?

    public init(
        device: String,
        transport: PairingTransport = LivePairingTransport(),
        onPaired: @escaping (String, String) -> Void
    ) {
        self.device = device
        self.transport = transport
        self.onPaired = onPaired
    }

    /// Parses a scanned QR string or pasted pairing link via Rust `pairTarget`.
    public func handleScanned(_ text: String) async {
        guard let target = pairTarget(typed: text) else {
            problem = "That doesn't look like a cooee pairing link."
            return
        }
        address = target.url
        if let scannedCode = target.code, !scannedCode.isEmpty {
            code = scannedCode
            await submitCode(url: target.url, code: scannedCode)
        } else {
            step = .code(url: target.url, prefilled: "")
        }
    }

    public func selectAddress(_ typed: String) {
        guard let target = pairTarget(typed: typed) else {
            problem = "Enter your Mac's address (for example mac.local:4747)."
            return
        }
        problem = nil
        address = target.url
        code = target.code ?? ""
        step = .code(url: target.url, prefilled: code)
    }

    public func submitCode(url: String? = nil, code inputCode: String? = nil) async {
        let rawURL = url ?? address
        guard let target = pairTarget(typed: rawURL) else {
            problem = "Enter your Mac's address first."
            return
        }
        let digits = (inputCode ?? code).filter(\.isNumber)
        guard digits.count >= 6 else {
            problem = "Enter the 6-digit pairing code."
            return
        }
        busy = true
        problem = nil
        defer { busy = false }
        do {
            let result = try await transport.pair(url: target.url, code: digits, device: device)
            switch result {
            case .paired(let token):
                finish(url: target.url, token: token)
            case .wrong(let left):
                problem = "Wrong code (\(left) tries left)."
            case .expired:
                problem = "That code expired. Open a fresh code on your Mac."
            case .limited(let wait):
                problem = "Too many tries. Wait \(wait)s and try again."
            }
        } catch {
            problem = error.localizedDescription
        }
    }

    public func requestApproval(url: String? = nil) async {
        let rawURL = url ?? address
        guard let target = pairTarget(typed: rawURL) else {
            problem = "Enter your Mac's address first."
            return
        }
        busy = true
        problem = nil
        defer { busy = false }
        do {
            let asked = try await transport.pairRequest(url: target.url, device: device)
            step = .waiting(url: target.url, word: asked.word, claim: asked.claim)
            startClaimPolling(url: target.url, claim: asked.claim)
        } catch {
            problem = error.localizedDescription
        }
    }

    public func cancelWaiting() async {
        pollTask?.cancel()
        pollTask = nil
        if case .waiting(let url, _, let claim) = step {
            try? await transport.pairCancel(url: url, claim: claim, device: device)
            step = .code(url: url, prefilled: code)
        }
    }

    public func stop() {
        pollTask?.cancel()
        pollTask = nil
        nearby.stop()
    }

    private func startClaimPolling(url: String, claim: String) {
        pollTask?.cancel()
        pollTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(1))
                guard let self else { return }
                do {
                    let result = try await self.transport.pairClaim(url: url, claim: claim, device: self.device)
                    switch result {
                    case .waiting:
                        continue
                    case .paired(let token):
                        self.finish(url: url, token: token)
                        return
                    case .declined(let by):
                        self.problem = by.isEmpty ? "Pairing request was declined." : "Declined by \(by)."
                        self.step = .code(url: url, prefilled: "")
                        return
                    case .gone:
                        self.problem = "Pairing request expired. Try again."
                        self.step = .code(url: url, prefilled: "")
                        return
                    }
                } catch {
                    self.problem = error.localizedDescription
                    return
                }
            }
        }
    }

    private func finish(url: String, token: String) {
        pollTask?.cancel()
        pollTask = nil
        nearby.stop()
        step = .paired(url: url, token: token)
        onPaired(url, token)
    }
}
