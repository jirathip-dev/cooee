// Thin Swift coordinator over Rust `SpeechStoreHandle`: all disk persistence (`pick.json`,
// model directories, atomic `fetched` markers, pruning) and Hugging Face downloads live in Rust.
import CooeeFFI
import Foundation

/// On-disk and download state of a `WhisperKit` speech variant.
public enum SpeechModelState: Sendable, Equatable {
    case notFetched
    case fetching(Double)
    case ready(URL)
    case failed(String)
}

/// Coordinates on-disk `WhisperKit` models and downloads via Rust `SpeechStoreHandle`.
public actor SpeechModelStore {
    public typealias CustomDownloader = @Sendable (SpeechVariant, @escaping @Sendable (Double) -> Void) async throws -> URL

    /// Shared default store so switching chats deduplicates in-flight downloads across call and recorder models.
    public static let shared = SpeechModelStore()

    private struct VariantKey: Hashable, Sendable {
        let repo: String
        let name: String
    }

    private static let defaultRepo = "argmaxinc/whisperkit-coreml"

    public let root: URL
    private let handle: SpeechStoreHandle?
    private let downloadEndpoint: String?
    private let customDownloader: CustomDownloader?
    private var inFlight: [VariantKey: Task<URL, Error>] = [:]
    private var progressByKey: [VariantKey: Double] = [:]
    private var failuresByKey: [VariantKey: String] = [:]
    private var progressObservers: [VariantKey: [UUID: @Sendable (Double) -> Void]] = [:]

    private static func key(for variant: SpeechVariant) -> VariantKey {
        let trimmedRepo = variant.repo.trimmingCharacters(in: .whitespacesAndNewlines)
        let effectiveRepo = trimmedRepo.isEmpty ? defaultRepo : trimmedRepo
        return VariantKey(repo: effectiveRepo, name: variant.name)
    }

    public init(
        root: URL = SpeechModelStore.defaultRoot(),
        pick: SpeechPick? = nil,
        downloadEndpoint: String? = nil,
        customDownloader: CustomDownloader? = nil
    ) {
        self.root = root
        self.downloadEndpoint = downloadEndpoint
        self.customDownloader = customDownloader
        self.handle = try? SpeechStoreHandle(root: root.path)
        if let pick, let handle {
            try? handle.setPick(pick: pick)
        }
    }

    /// Whether a custom endpoint or test downloader was explicitly configured.
    nonisolated public var hasCustomDownloader: Bool {
        downloadEndpoint != nil || customDownloader != nil
    }

    /// Tokenizer cache folder managed by Rust under `<root>/tokenizers`.
    public func tokenizerFolder() -> URL {
        if let path = handle?.tokenizerFolder() {
            return URL(fileURLWithPath: path, isDirectory: true)
        }
        return root.appendingPathComponent("tokenizers", isDirectory: true)
    }

    /// Reconciles the persisted pick against `catalog` in Rust and saves the updated pick.
    public func reconcile(with catalog: SpeechCatalog) -> ReconciledPick {
        if let handle, let result = try? handle.reconcile(catalog: catalog) {
            return result
        }
        return reconcileSpeechPick(pick: currentPick(), catalog: catalog)
    }

    /// Persists the preferred variant pick via Rust.
    public func setPick(_ next: SpeechPick) {
        try? handle?.setPick(pick: next)
    }

    /// Reads the persisted pick from Rust.
    public func currentPick() -> SpeechPick {
        handle?.currentPick() ?? SpeechPick(name: nil, kept: nil)
    }

    /// Canonical folder path on disk for `variant`, computed and validated by Rust.
    public func folder(for variant: SpeechVariant) -> URL {
        if let path = try? handle?.folder(variant: variant) {
            return URL(fileURLWithPath: path, isDirectory: true)
        }
        let key = Self.key(for: variant)
        return root.appendingPathComponent("models", isDirectory: true)
            .appendingPathComponent(key.repo, isDirectory: true)
            .appendingPathComponent(key.name, isDirectory: true)
    }

    /// Returns the model folder URL if Rust confirms a valid `fetched` marker on disk.
    public func readyFolder(for variant: SpeechVariant) -> URL? {
        guard let path = handle?.readyFolder(variant: variant) else { return nil }
        return URL(fileURLWithPath: path, isDirectory: true)
    }

    /// Inspects current on-disk or download state for `variant`.
    public func state(for variant: SpeechVariant) -> SpeechModelState {
        let key = Self.key(for: variant)
        if let dir = readyFolder(for: variant) { return .ready(dir) }
        if let progress = progressByKey[key] { return .fetching(progress) }
        if let failure = failuresByKey[key] { return .failed(failure) }
        return .notFetched
    }

    /// Records a downloaded model directory with its atomic `fetched` marker via Rust.
    public func markFetched(variant: SpeechVariant) throws -> URL {
        guard let handle else { throw TranscribeError.failed("Speech store unavailable") }
        let key = Self.key(for: variant)
        let path = try handle.markFetched(variant: variant)
        failuresByKey.removeValue(forKey: key)
        progressByKey.removeValue(forKey: key)
        return URL(fileURLWithPath: path, isDirectory: true)
    }

    /// Deletes a previously downloaded model directory via Rust.
    public func remove(variant: SpeechVariant) throws {
        guard let handle else { throw TranscribeError.failed("Speech store unavailable") }
        let key = Self.key(for: variant)
        try handle.remove(variant: variant)
        failuresByKey.removeValue(forKey: key)
        progressByKey.removeValue(forKey: key)
    }

    /// Downloads `variant` via Rust `SpeechStoreHandle.downloadVariant` (deduplicated per effective
    /// repository and variant name) and returns the ready model folder URL.
    public func download(
        variant: SpeechVariant,
        onProgress: (@Sendable (Double) -> Void)? = nil
    ) async throws -> URL {
        if let ready = readyFolder(for: variant) {
            onProgress?(1.0)
            return ready
        }
        let key = Self.key(for: variant)
        let observerId = UUID()
        if let onProgress {
            progressObservers[key, default: [:]][observerId] = onProgress
        }
        defer { removeObserver(key: key, id: observerId) }

        if let existing = inFlight[key] {
            if let current = progressByKey[key] {
                onProgress?(current)
            }
            return try await existing.value
        }

        guard let handle else { throw TranscribeError.failed("Speech store unavailable") }
        failuresByKey.removeValue(forKey: key)
        progressByKey[key] = 0

        let endpoint = self.downloadEndpoint
        let downloader = self.customDownloader
        let emit: @Sendable (Double) -> Void = { [weak self] frac in
            Task { await self?.recordProgress(key: key, fraction: frac) }
        }
        let task = Task<URL, Error> {
            if let downloader {
                let url = try await downloader(variant, emit)
                _ = try handle.markFetched(variant: variant)
                try? handle.pruneOthers(keep: variant)
                return url
            }
            let listener = ProgressBridge(onProgress: emit)
            let path = try await handle.downloadVariant(
                variant: variant, endpoint: endpoint, listener: listener)
            return URL(fileURLWithPath: path, isDirectory: true)
        }
        inFlight[key] = task
        do {
            let url = try await task.value
            inFlight.removeValue(forKey: key)
            progressByKey.removeValue(forKey: key)
            failuresByKey.removeValue(forKey: key)
            return url
        } catch {
            inFlight.removeValue(forKey: key)
            progressByKey.removeValue(forKey: key)
            failuresByKey[key] = error.localizedDescription
            throw error
        }
    }

    private func recordProgress(key: VariantKey, fraction: Double) {
        guard inFlight[key] != nil else { return }
        let clamped = max(0, min(1, fraction))
        progressByKey[key] = clamped
        for callback in progressObservers[key]?.values ?? [:].values {
            callback(clamped)
        }
    }

    private func removeObserver(key: VariantKey, id: UUID) {
        progressObservers[key]?.removeValue(forKey: id)
        if progressObservers[key]?.isEmpty == true {
            progressObservers.removeValue(forKey: key)
        }
    }

    public static func defaultRoot() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return base.appendingPathComponent("Cooee/Speech", isDirectory: true)
    }

    public static func defaultTokenizerFolder() -> URL {
        defaultRoot().appendingPathComponent("tokenizers", isDirectory: true)
    }
}

private final class ProgressBridge: SpeechDownloadListener, Sendable {
    private let onProgressHandler: @Sendable (Double) -> Void

    init(onProgress: @escaping @Sendable (Double) -> Void) {
        self.onProgressHandler = onProgress
    }

    func onProgress(fraction: Double) {
        onProgressHandler(fraction)
    }
}
