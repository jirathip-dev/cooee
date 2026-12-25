// Strictly offline `WhisperKit` subclass that validates Rust-provisioned local tokenizers
// before `ModelUtilities.loadTokenizer` can ever fall back to Swift-side Hugging Face downloads.
import Foundation
@preconcurrency import WhisperKit

internal final class OfflineWhisperKit: WhisperKit {
    override func loadTokenizerIfNeeded() async throws {
        guard tokenizer == nil else { return }
        guard let logitsDim = textDecoder.logitsSize, let encoderDim = audioEncoder.embedSize else {
            throw WhisperError.tokenizerUnavailable()
        }
        let repo = Self.tokenizerRepo(logitsDim: logitsDim, encoderDim: encoderDim)
        let resolvedBase = Self.effectiveTokenizerBase(
            repo: repo, tokenizerFolder: tokenizerFolder, modelFolder: modelFolder)
        tokenizerFolder = resolvedBase
        _ = try await Self.validateOfflineTokenizer(
            repo: repo, tokenizerFolder: resolvedBase, modelFolder: modelFolder)
        try await super.loadTokenizerIfNeeded()
    }

    static func tokenizerRepo(logitsDim: Int, encoderDim: Int) -> String {
        if logitsDim == 51_866 { return "openai/whisper-large-v3" }
        if logitsDim == 51_865 {
            switch encoderDim {
            case 384: return "openai/whisper-tiny"
            case 512: return "openai/whisper-base"
            case 768: return "openai/whisper-small"
            case 1024: return "openai/whisper-medium"
            case 1280: return "openai/whisper-large-v2"
            default: return "openai/whisper-base"
            }
        }
        if logitsDim == 51_864 {
            switch encoderDim {
            case 384: return "openai/whisper-tiny.en"
            case 512: return "openai/whisper-base.en"
            case 768: return "openai/whisper-small.en"
            case 1024: return "openai/whisper-medium.en"
            default: return "openai/whisper-base.en"
            }
        }
        return "openai/whisper-base"
    }

    static func effectiveTokenizerBase(repo: String, tokenizerFolder: URL?, modelFolder: URL?) -> URL? {
        if let tokenizerFolder,
            hasTokenizerJson(in: tokenizerFolder.appendingPathComponent("models/\(repo)", isDirectory: true))
                || hasTokenizerJson(in: tokenizerFolder)
        {
            return tokenizerFolder
        }
        if let modelFolder {
            let storeRoot = modelFolder
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .deletingLastPathComponent()
            let sibling = storeRoot.appendingPathComponent("tokenizers", isDirectory: true)
            if hasTokenizerJson(in: sibling.appendingPathComponent("models/\(repo)", isDirectory: true)) {
                return sibling
            }
        }
        return tokenizerFolder
    }

    static func validateOfflineTokenizer(
        repo: String, tokenizerFolder: URL?, modelFolder: URL?
    ) async throws -> URL {
        var searchPaths: [URL] = []
        if let tokenizerFolder {
            searchPaths.append(tokenizerFolder.appendingPathComponent("models/\(repo)", isDirectory: true))
            searchPaths.append(tokenizerFolder)
        }
        if let modelFolder {
            searchPaths.append(modelFolder)
            searchPaths.append(modelFolder.appendingPathComponent("models/\(repo)", isDirectory: true))
        }
        guard let firstMatch = searchPaths.first(where: hasTokenizerJson) else {
            throw TranscribeError.failed("Offline Whisper tokenizer missing for \(repo)")
        }
        let cfg = firstMatch.appendingPathComponent("tokenizer_config.json")
        guard FileManager.default.fileExists(atPath: cfg.path) else {
            throw TranscribeError.failed("Offline Whisper tokenizer config missing for \(repo)")
        }
        try verifyTokenizerJsonStructure(in: firstMatch, repo: repo)
        // Validate local JSON/config parsing up front so ModelUtilities.loadTokenizer cannot fall through to Hub.
        _ = try await AutoTokenizerWrapper.from(modelFolder: firstMatch)
        return firstMatch
    }

    private static func verifyTokenizerJsonStructure(in folder: URL, repo: String) throws {
        let tokData = try Data(contentsOf: folder.appendingPathComponent("tokenizer.json"))
        let cfgData = try Data(contentsOf: folder.appendingPathComponent("tokenizer_config.json"))
        guard
            let tokObj = try JSONSerialization.jsonObject(with: tokData) as? [String: Any],
            (try JSONSerialization.jsonObject(with: cfgData) as? [String: Any]) != nil,
            let model = tokObj["model"] as? [String: Any],
            model["vocab"] is [String: Any],
            model["merges"] is [Any]
        else {
            throw TranscribeError.failed("Offline Whisper tokenizer invalid for \(repo)")
        }
    }

    static func hasAnyLocalTokenizer(modelFolder: URL, tokenizerFolder: URL) -> Bool {
        if hasTokenizerPair(in: modelFolder) || hasTokenizerPair(in: tokenizerFolder) { return true }
        let storeRoot = modelFolder
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        let bases = [tokenizerFolder, storeRoot.appendingPathComponent("tokenizers", isDirectory: true), modelFolder]
        for base in bases {
            let openai = base.appendingPathComponent("models/openai", isDirectory: true)
            let children = (try? FileManager.default.contentsOfDirectory(
                at: openai, includingPropertiesForKeys: nil)) ?? []
            if children.contains(where: hasTokenizerPair) { return true }
        }
        return false
    }

    private static func hasTokenizerJson(in folder: URL) -> Bool {
        FileManager.default.fileExists(atPath: folder.appendingPathComponent("tokenizer.json").path)
    }

    private static func hasTokenizerPair(in folder: URL) -> Bool {
        hasTokenizerJson(in: folder)
            && FileManager.default.fileExists(atPath: folder.appendingPathComponent("tokenizer_config.json").path)
    }
}
