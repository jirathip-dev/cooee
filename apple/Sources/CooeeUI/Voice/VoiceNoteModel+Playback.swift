// Chat-bubble playback (play, pause in place, resume, stop, and audio caching) for `VoiceNoteModel`.
import Foundation

extension VoiceNoteModel {
    /// Playback progress (`0...1`) for `filename` while playing or paused, else `0`.
    public func progress(for filename: String) -> Double {
        (playingFile == filename || pausedFile == filename) ? playbackProgress : 0
    }

    /// Toggles playback of a voice note bubble: plays, pauses in place, or resumes from the paused position.
    public func togglePlayback(filename: String, threadId: String, chatService: ChatService?) async {
        guard !isCapturing else { return }
        if playingFile == filename { await pausePlayback(); return }
        if pausedFile == filename, await resumePausedPlayback(filename: filename) { return }
        await stopPlayback()
        guard !isCapturing else { return }
        playbackGeneration &+= 1
        let gen = playbackGeneration
        do {
            let data: Data
            if let cached = audioCache.audio(for: filename) {
                data = cached
            } else if let chatService {
                let fetched = try await chatService.file(thread: threadId, name: filename)
                guard playbackGeneration == gen, !isCapturing else { return }
                audioCache.keep(fetched, for: filename); data = fetched
            } else { return }

            guard playbackGeneration == gen, !isCapturing else { return }
            playingFile = filename; pausedFile = nil; playbackProgress = 0
            try await service.play(data: data, onProgress: progressHandler(filename: filename, generation: gen))
            guard playbackGeneration == gen, !isCapturing else {
                await reconcileSupersededPlayback()
                return
            }
        } catch {
            guard playbackGeneration == gen else { return }
            playingFile = nil; pausedFile = nil; playbackProgress = 0
            self.error = error.localizedDescription
        }
    }

    /// Pauses active voice note playback in place without resetting progress.
    public func pausePlayback() async {
        guard let activeFile = playingFile else { return }
        playbackGeneration &+= 1
        pausedFile = activeFile; playingFile = nil
        await service.pausePlayback()
    }

    /// Stops any active or paused voice note playback and resets progress.
    public func stopPlayback() async {
        playbackGeneration &+= 1
        playingFile = nil; pausedFile = nil; playbackProgress = 0
        await service.stopPlayback()
    }

    /// Seeds local playback cache (useful after sending a fresh voice note or in tests).
    public func cacheAudio(_ data: Data, for filename: String) {
        audioCache.keep(data, for: filename)
    }

    private func resumePausedPlayback(filename: String) async -> Bool {
        guard !isCapturing else { return false }
        playbackGeneration &+= 1
        let gen = playbackGeneration
        playingFile = filename; pausedFile = nil
        do {
            let resumed = try await service.resumePlayback(
                onProgress: progressHandler(filename: filename, generation: gen))
            guard playbackGeneration == gen, !isCapturing else {
                await reconcileSupersededPlayback()
                return true
            }
            if !resumed { playingFile = nil }
            return resumed
        } catch {
            guard playbackGeneration == gen else { return true }
            playingFile = nil; pausedFile = nil; playbackProgress = 0
            self.error = error.localizedDescription
            return true
        }
    }

    private func reconcileSupersededPlayback() async {
        if playingFile == nil && pausedFile == nil {
            await service.stopPlayback()
        } else if playingFile == nil && pausedFile != nil {
            await service.pausePlayback()
        }
    }

    private func progressHandler(filename: String, generation gen: UInt64) -> @Sendable (Double, Bool) -> Void {
        { [weak self] progress, stillPlaying in
            Task { @MainActor [weak self] in
                guard let self, self.playbackGeneration == gen, !self.isCapturing, self.playingFile == filename else {
                    return
                }
                self.playbackProgress = progress
                if !stillPlaying {
                    self.playingFile = nil; self.pausedFile = nil; self.playbackProgress = 0
                }
            }
        }
    }
}
