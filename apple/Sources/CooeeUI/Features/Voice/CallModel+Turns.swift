// Turn-reducer command execution, signal routing, transcription, and TTS playback helpers for `CallModel`.
import CooeeFFI
import Foundation

extension CallModel {
    internal func listenToSignals(_ signals: AsyncStream<CallSignal>) {
        signalTask?.cancel()
        let gen = startGeneration
        signalTask = Task { [weak self] in
            for await signal in signals {
                guard !Task.isCancelled, let self, self.active, self.startGeneration == gen else { break }
                self.handleSignal(signal)
            }
        }
    }

    internal func handleSignal(_ signal: CallSignal) {
        switch signal {
        case .vad(.speech): run(engine.reduce(event: .speech))
        case .vad(.silence): run(engine.reduce(event: .silence))
        case .segmentReady: run(engine.reduce(event: .segmentReady))
        case .level(let v): inputLevel = v
        case .outputLevel(let v): outputLevel = v
        case .interrupted: run(engine.reduce(event: .interrupted))
        case .resumed: resumeAudioAfterInterruption()
        case .routeChanged(let next):
            route = next
            speaker = (next == .speaker)
        case .error(let reason):
            failOnceHeard(reason)
        }
    }

    /// Fails the call after the words already being written down are sent.
    private func failOnceHeard(_ reason: String) {
        let gen = startGeneration
        let heard = lastTakeTask
        Task { [weak self] in
            await heard?.value
            guard let self, self.active, self.startGeneration == gen else { return }
            self.run(self.engine.reduce(event: .failed(reason: reason)))
        }
    }

    private func resumeAudioAfterInterruption() {
        let audio = self.audio
        let gen = startGeneration
        Task { [weak self] in
            do {
                try await audio.resume()
            } catch {
                guard let self, self.active, self.startGeneration == gen else { return }
                self.run(self.engine.reduce(event: .failed(reason: error.localizedDescription)))
            }
        }
    }

    internal func syncSnapshot() {
        let wasPlaying = snapshot.playing
        snapshot = engine.snapshot()
        if snapshot.playing != wasPlaying {
            let playing = snapshot.playing
            let audio = self.audio
            Task { await audio.setPlaying(playing) }
        }
    }

    internal func run(_ commands: [TurnCommand]) {
        syncSnapshot()
        for command in commands {
            switch command {
            case .hush: hushPlayback()
            case .play(let text):
                if let line = spokenLine(markdown: text, languages: languages, engine: voiceEngine, voice: voiceId) {
                    enqueueSpoken(line)
                } else {
                    run(engine.reduce(event: .playbackDrained))
                }
            case .speak(let line):
                enqueueSpoken(line)
            case .schedulePause(let delayMs, let generation):
                schedulePause(delayMs: delayMs, generation: generation)
            case .cancelPause:
                pauseTask?.cancel()
                pauseTask = nil
            case .take(let useWhisper):
                enqueueTake(isSegment: false, useWhisper: useWhisper)
            case .takeSegment(let useWhisper):
                enqueueTake(isSegment: true, useWhisper: useWhisper)
            case .discard:
                cancelTakes()
                let audio = self.audio
                Task { await audio.discard() }
            }
        }
    }

    internal func schedulePause(delayMs: UInt32, generation: UInt64) {
        pauseTask?.cancel()
        let wait = pauseWait
        let callGen = startGeneration
        pauseTask = Task { [weak self] in
            await wait(delayMs)
            guard !Task.isCancelled, let self, self.active, self.startGeneration == callGen else { return }
            self.run(self.engine.reduce(event: .elapsed(generation: generation)))
        }
    }

    private func enqueueTake(isSegment: Bool, useWhisper: Bool) {
        let folder = readyModelFolder
        let loc = locale
        let nameHints = hints
        let gen = takeGeneration
        let callGen = startGeneration
        let id = UUID()
        let previous = lastTakeTask
        let previousSegment = lastSegmentTask
        let audio = self.audio
        let transcribe = Task {
            await previousSegment?.value
            try Task.checkCancellation()
            if isSegment {
                return try await audio.takeSegment(
                    useWhisper: useWhisper, modelFolder: folder, locale: loc, hints: nameHints)
            }
            return try await audio.take(
                useWhisper: useWhisper, modelFolder: folder, locale: loc, hints: nameHints)
        }
        let task = Task { [weak self] in
            defer {
                if let self {
                    self.takeTasks.removeValue(forKey: id)
                    if self.takeTasks.isEmpty {
                        self.lastTakeTask = nil
                        self.lastSegmentTask = nil
                    }
                }
            }
            let result: Result<String, Error> = await withTaskCancellationHandler {
                do {
                    return .success(try await transcribe.value)
                } catch {
                    return .failure(error)
                }
            } onCancel: {
                transcribe.cancel()
            }
            await previous?.value
            guard let self, !Task.isCancelled, self.active, self.takeGeneration == gen,
                self.startGeneration == callGen
            else { return }
            if isSegment {
                self.finishSegmentTake(result)
            } else {
                await self.finishTake(result)
            }
        }
        takeTasks[id] = task
        lastTakeTask = task
        lastSegmentTask = isSegment ? task : nil
    }

    internal func cancelTakes() {
        takeGeneration &+= 1
        let tasks = takeTasks.values
        takeTasks.removeAll()
        lastTakeTask = nil
        lastSegmentTask = nil
        pendingSegments.removeAll()
        for task in tasks { task.cancel() }
    }

    private func finishSegmentTake(_ result: Result<String, Error>) {
        switch result {
        case .success(let text):
            let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty { pendingSegments.append(trimmed) }
            run(engine.reduce(event: .takeFinished(spokeText: !trimmed.isEmpty)))
        case .failure(TranscribeError.emptyAudio):
            run(engine.reduce(event: .takeFinished(spokeText: false)))
        case .failure(let error):
            if AppleSpeechTranscriber.isNoSpeech(error) {
                run(engine.reduce(event: .takeFinished(spokeText: false)))
            } else {
                run(engine.reduce(event: .failed(reason: error.localizedDescription)))
            }
        }
    }

    private func finishTake(_ result: Result<String, Error>) async {
        let prior = pendingSegments
        pendingSegments.removeAll()
        switch result {
        case .success(let text):
            let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
            let combined = (prior + (trimmed.isEmpty ? [] : [trimmed])).joined(separator: " ")
            run(engine.reduce(event: .takeFinished(spokeText: !combined.isEmpty)))
            if !combined.isEmpty { await sendTranscript(combined) }
        case .failure(TranscribeError.emptyAudio):
            let combined = prior.joined(separator: " ")
            run(engine.reduce(event: .takeFinished(spokeText: !combined.isEmpty)))
            if !combined.isEmpty { await sendTranscript(combined) }
        case .failure(let error):
            if AppleSpeechTranscriber.isNoSpeech(error) {
                let combined = prior.joined(separator: " ")
                run(engine.reduce(event: .takeFinished(spokeText: !combined.isEmpty)))
                if !combined.isEmpty { await sendTranscript(combined) }
            } else {
                run(engine.reduce(event: .failed(reason: error.localizedDescription)))
            }
        }
    }

    internal func sendTranscript(_ text: String) async {
        let gen = startGeneration
        appendTranscript(fromYou: true, text: text)
        guard let service, let threadId else { return }
        sending = true
        defer { if startGeneration == gen { sending = false } }
        do {
            try await service.say(thread: threadId, text: text, randomId: randomID(), queue: isWorking())
        } catch {
            guard active, startGeneration == gen else { return }
            run(engine.reduce(event: .failed(reason: error.localizedDescription)))
        }
    }

    internal func enqueueSpoken(_ line: SpokenLine) {
        spokenQueue.append(line)
        guard playTask == nil else { return }
        let gen = playGeneration
        playTask = Task { [weak self] in
            guard let self else { return }
            while !Task.isCancelled, self.active, self.playGeneration == gen, !self.spokenQueue.isEmpty {
                let next = self.spokenQueue.removeFirst()
                self.speakingLine = next.text
                try? await self.audio.speak(next)
            }
            guard self.playGeneration == gen else { return }
            self.speakingLine = ""
            self.playTask = nil
            if self.active {
                self.run(self.engine.reduce(event: .playbackDrained))
            }
        }
    }

    internal func hushPlayback() {
        playGeneration &+= 1
        playTask?.cancel()
        playTask = nil
        spokenQueue.removeAll()
        speakingLine = ""
        outputLevel = 0
        let audio = self.audio
        Task { await audio.hush() }
    }

    internal func appendTranscript(fromYou: Bool, text: String) {
        transcript.append(CallLine(fromYou: fromYou, text: text))
        if transcript.count > 12 { transcript.removeFirst(transcript.count - 12) }
    }

    /// Downloads `variant` via Rust `SpeechStoreHandle` in the background while Apple Speech serves turns,
    /// upgrading `readyModelFolder` and the Rust turn engine as soon as the model is fetched.
    internal func ensureModelReady(variant: SpeechVariant, generation gen: UInt64) {
        modelDownloadTask?.cancel()
        let store = self.store
        modelDownloadTask = Task { [weak self] in
            do {
                let folder = try await store.download(variant: variant) { [weak self] fraction in
                    let pct = Int((fraction * 100).rounded())
                    Task { @MainActor [weak self] in
                        guard let self, self.startGeneration == gen, self.readyModelFolder == nil else { return }
                        self.modelNote = "Downloading \(variant.label)… \(pct)%"
                    }
                }
                guard let self, self.startGeneration == gen else { return }
                self.readyModelFolder = folder
                self.modelNote = nil
                self.run(self.engine.reduce(event: .ready(ready: true)))
            } catch {
                guard let self, self.startGeneration == gen else { return }
                self.modelNote = "Speech model download failed: \(error.localizedDescription)"
            }
        }
    }
}
