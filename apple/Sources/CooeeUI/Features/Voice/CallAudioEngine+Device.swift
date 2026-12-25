// Keeps a call going when the audio device changes: the system stops the engine then, as when earbuds connect.
import AVFoundation
import Foundation

extension LiveCallAudioEngine {
    internal func followDevice(of engine: AVAudioEngine) {
        forgetDevice()
        deviceWatch = NotificationCenter.default.addObserver(
            forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil
        ) { [weak self] _ in
            Task { await self?.deviceChanged() }
        }
    }

    internal func forgetDevice() {
        if let deviceWatch { NotificationCenter.default.removeObserver(deviceWatch) }
        deviceWatch = nil
    }

    /// Whether the engine was stopped under a call that goes on. An interruption ends with `resume()`.
    internal var needsRebuild: Bool {
        continuation != nil && !interrupted && !rebuilding && !hasRunningEngine()
    }

    /// Sends what was said before the change as a turn: the old device never reports the silence that would end it.
    internal func endWordsSaidSoFar() {
        gate?.reset()
        if capturing { continuation?.yield(.vad(.silence)) }
    }

    internal func deviceChanged() async {
        guard needsRebuild, let token = activeToken, isCurrentSession(token) else { return }
        rebuilding = true
        defer { rebuilding = false }
        endWordsSaidSoFar()
        for wait in [0, 300, 900] {
            try? await Task.sleep(for: .milliseconds(wait))
            guard isCurrentSession(token), !interrupted, let cont = continuation else { return }
            if (try? restartEngineGraph(cont: cont)) != nil { return }
        }
        continuation?.yield(.error("The microphone stopped when the audio device changed."))
    }
}
