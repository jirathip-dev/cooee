// Capture, VAD gating, ordered long-utterance segment rollover, and transcription for `LiveCallAudioEngine`.
import CooeeFFI
import Foundation

extension LiveCallAudioEngine {
    public func take(useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String] = []) async throws -> String {
        var segments = completedSegments
        completedSegments.removeAll(keepingCapacity: true)
        if !utterance.isEmpty {
            segments.append(utterance)
            utterance.removeAll(keepingCapacity: true)
        }
        capturing = false
        return try await transcribeSegments(
            segments, useWhisper: useWhisper, modelFolder: modelFolder, locale: locale, hints: hints)
    }

    public func takeSegment(
        useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String] = []
    ) async throws -> String {
        guard !completedSegments.isEmpty else { return "" }
        let segment = completedSegments.removeFirst()
        return try await transcribeSamples(
            segment, useWhisper: useWhisper, modelFolder: modelFolder, locale: locale, hints: hints)
    }

    public func discard() async {
        clearCaptureBuffers(keepingCapacity: true)
        gate?.reset()
    }

    internal func currentMuted() -> Bool { muted }

    internal func queuedSegmentCount() -> Int { completedSegments.count }

    internal func beginTestSession(turns: TurnsConfig) async -> AsyncStream<CallSignal> {
        await stop()
        startToken &+= 1
        activeToken = startToken
        await resetCallPipeline(turns: turns)
        let (stream, cont) = AsyncStream.makeStream(of: CallSignal.self)
        continuation = cont
        return stream
    }

    internal func ingestForTesting(_ samples: [Float]) async { await ingest(samples: samples) }

    internal func ingest(samples: [Float]) async {
        guard !muted, let gate else { return }
        pendingFrame.append(contentsOf: samples)
        while pendingFrame.count >= Self.frameSize {
            let frame = Array(pendingFrame.prefix(Self.frameSize))
            pendingFrame.removeFirst(Self.frameSize)
            let frameRms = AudioResampler.rms(of: frame)
            if let throttled = meter.take(rms: frameRms, frameMs: Self.frameMs) {
                continuation?.yield(.level(throttled))
            }
            await processFrame(frame, gate: gate)
        }
    }

    private func processFrame(_ frame: [Float], gate: VoiceGateHandle) async {
        let token = startToken
        let prob = await detector.score(frame16k: frame)
        guard isCurrentSession(token), !muted else { return }
        let edge = gate.feed(probability: prob, frameMs: Self.frameMs, playing: playingOutput || replyPlaying)
        switch edge {
        case .speech:
            if !capturing {
                capturing = true
                utterance.removeAll(keepingCapacity: true)
                appendUtterance(preRoll)
                preRoll.removeAll(keepingCapacity: true)
            }
            appendUtterance(frame)
            continuation?.yield(.vad(.speech))
        case .silence:
            appendUtterance(frame)
            continuation?.yield(.vad(.silence))
        case nil:
            if capturing { appendUtterance(frame) } else { appendPreRoll(frame) }
        }
    }

    private func appendPreRoll(_ frame: [Float]) {
        preRoll.append(contentsOf: frame)
        if preRoll.count > Self.preRollCapacity { preRoll.removeFirst(preRoll.count - Self.preRollCapacity) }
    }

    private func appendUtterance(_ frame: [Float]) {
        var remaining = frame[...]
        while !remaining.isEmpty {
            let space = maxSegmentSamples - utterance.count
            if space <= 0 {
                completedSegments.append(utterance)
                utterance = []
                continuation?.yield(.segmentReady)
                continue
            }
            let count = min(space, remaining.count)
            utterance.append(contentsOf: remaining.prefix(count))
            remaining = remaining.dropFirst(count)
            if utterance.count >= maxSegmentSamples {
                completedSegments.append(utterance)
                utterance = []
                continuation?.yield(.segmentReady)
            }
        }
    }

    private func transcribeSegments(
        _ segments: [[Float]], useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String]
    ) async throws -> String {
        var parts: [String] = []
        for segment in segments {
            let text = try await transcribeSamples(
                segment, useWhisper: useWhisper, modelFolder: modelFolder, locale: locale, hints: hints
            ).trimmingCharacters(in: .whitespacesAndNewlines)
            if !text.isEmpty { parts.append(text) }
        }
        return parts.joined(separator: " ")
    }

    private func transcribeSamples(
        _ samples: [Float], useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String]
    ) async throws -> String {
        guard samples.count >= 1_600 else { return "" }
        if useWhisper {
            let transcriber = WhisperKitTranscriber(
                runtime: whisperRuntime, modelFolder: modelFolder, fallback: appleFallback)
            return try await transcriber.transcribe(samples16k: samples, locale: locale, hints: hints)
        }
        return try await appleFallback.transcribe(samples16k: samples, locale: locale, hints: hints)
    }
}
