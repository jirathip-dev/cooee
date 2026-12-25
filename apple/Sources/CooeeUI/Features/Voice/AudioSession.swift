// Single AVAudioSession owner on iOS (no-op defaults on macOS): configures voice-chat AEC calls,
// voice-note recording, and playback without fighting over the shared audio session.
import AVFoundation
import Foundation

/// Active audio output route.
public enum AudioRoute: Sendable, Equatable {
    case speaker
    case earpiece
    case headset
}

/// System audio session lifecycle events surfaced to the active call or recorder.
public enum SessionNotice: Sendable, Equatable {
    case interrupted
    case resumed
    case routeChanged(AudioRoute)
}

/// Active owner holding a lease on the shared audio session.
public enum AudioSessionOwner: Hashable, Sendable {
    case call
    case recording
    case dictation
    case playback
}

/// Logical mode currently applied to the shared audio session.
public enum AudioSessionMode: Equatable, Sendable {
    case inactive
    case call(speaker: Bool)
    case recording
    case playback
}

/// Category and port-override configuration applied to an iOS voice-chat call session.
internal struct CallAudioConfig: Equatable, Sendable {
    let defaultToSpeaker: Bool
    let overrideSpeaker: Bool
}

/// Coordinates `AVAudioSession` transitions across calls, voice notes, and playback without
/// letting short-lived recording/playback clobber or deactivate an active live call.
public actor AudioSessionController {
    public static let shared = AudioSessionController()

    private var speakerPreferred = true
    private var owners: Set<AudioSessionOwner> = []
    public private(set) var mode: AudioSessionMode = .inactive
    internal private(set) var appliedCallConfig: CallAudioConfig?
    internal private(set) var deactivateCount = 0

    public init() {}

    internal static func callConfig(speaker: Bool) -> CallAudioConfig {
        CallAudioConfig(defaultToSpeaker: speaker, overrideSpeaker: speaker)
    }

    /// Checks and requests system microphone permission before starting audio capture.
    public static func requestMicrophonePermission() async -> Bool {
        switch AVAudioApplication.shared.recordPermission {
        case .granted:
            return true
        case .denied:
            return false
        case .undetermined:
            return await AVAudioApplication.requestRecordPermission()
        @unknown default:
            return await AVAudioApplication.requestRecordPermission()
        }
    }

    /// Activates voice-processed duplex audio for a live call.
    public func configureForCall(speaker: Bool) throws {
        speakerPreferred = speaker
        try apply(mode: .call(speaker: speaker), force: true)
        owners.insert(.call)
    }

    /// Switches between speakerphone and earpiece during a call, clearing `.defaultToSpeaker`
    /// when routing to the receiver so `.none` does not fall back to the loudspeaker.
    public func setSpeaker(_ enabled: Bool) throws {
        speakerPreferred = enabled
        let config = Self.callConfig(speaker: enabled)
        guard owners.contains(.call) else { return }
        #if os(iOS)
            try Self.applyCallRoute(config, activate: false)
        #endif
        appliedCallConfig = config
        mode = .call(speaker: enabled)
    }

    /// Activates audio for recording a composer voice note or dictation without disturbing an active call.
    public func configureForRecording(owner: AudioSessionOwner = .recording) throws {
        if owners.contains(.call) {
            owners.insert(owner)
            return
        }
        try apply(mode: .recording, force: false)
        owners.insert(owner)
    }

    /// Activates audio for playing back a recorded voice note without disturbing an active call or recorder.
    public func configureForPlayback(owner: AudioSessionOwner = .playback) throws {
        if owners.contains(.call) || owners.contains(.recording) || owners.contains(.dictation) {
            owners.insert(owner)
            return
        }
        try apply(mode: .playback, force: false)
        owners.insert(owner)
    }

    /// Releases `owner`'s lease (or all leases when `nil`) and only deactivates the session once no owner remains.
    public func deactivate(owner: AudioSessionOwner? = nil) {
        if let owner {
            owners.remove(owner)
        } else {
            owners.removeAll()
        }
        if owners.contains(.call) {
            if case .call = mode { return }
            try? apply(mode: .call(speaker: speakerPreferred), force: true)
            return
        }
        if owners.contains(.recording) || owners.contains(.dictation) {
            if mode != .recording {
                try? apply(mode: .recording, force: false)
            }
            return
        }
        if owners.contains(.playback) {
            if mode != .playback {
                try? apply(mode: .playback, force: false)
            }
            return
        }
        guard mode != .inactive else { return }
        mode = .inactive
        appliedCallConfig = nil
        deactivateCount += 1
        #if os(iOS)
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        #endif
    }

    private func apply(mode next: AudioSessionMode, force: Bool) throws {
        guard force || mode != next else { return }
        switch next {
        case .call(let speaker):
            let config = Self.callConfig(speaker: speaker)
            #if os(iOS)
                try Self.applyCallRoute(config, activate: true)
            #endif
            appliedCallConfig = config
        case .recording:
            #if os(iOS)
                let session = AVAudioSession.sharedInstance()
                try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetoothHFP])
                try session.setAllowHapticsAndSystemSoundsDuringRecording(true)
                try session.setActive(true)
            #endif
            appliedCallConfig = nil
        case .playback:
            #if os(iOS)
                let session = AVAudioSession.sharedInstance()
                try session.setCategory(.playback, mode: .default)
                try session.setActive(true)
            #endif
            appliedCallConfig = nil
        case .inactive:
            #if os(iOS)
                try AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
            #endif
            appliedCallConfig = nil
        }
        mode = next
    }

    #if os(iOS)
        private static func applyCallRoute(_ config: CallAudioConfig, activate: Bool) throws {
            let session = AVAudioSession.sharedInstance()
            var options: AVAudioSession.CategoryOptions = [.allowBluetoothHFP, .allowBluetoothA2DP]
            if config.defaultToSpeaker {
                options.insert(.defaultToSpeaker)
            }
            try session.setCategory(.playAndRecord, mode: .voiceChat, options: options)
            if activate {
                try session.setActive(true)
            }
            try session.overrideOutputAudioPort(config.overrideSpeaker ? .speaker : .none)
        }
    #endif

    /// Current output route.
    public func currentRoute() -> AudioRoute {
        #if os(iOS)
            return Self.classify(AVAudioSession.sharedInstance().currentRoute)
        #else
            return speakerPreferred ? .speaker : .earpiece
        #endif
    }

    /// Stream of audio interruptions and route changes.
    public nonisolated func notices() -> AsyncStream<SessionNotice> {
        #if os(iOS)
            return AsyncStream { continuation in
                let center = NotificationCenter.default
                let interruptToken = ObserverToken(
                    center.addObserver(
                        forName: AVAudioSession.interruptionNotification, object: nil, queue: nil
                    ) { note in
                        guard
                            let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
                            let type = AVAudioSession.InterruptionType(rawValue: raw)
                        else { return }
                        switch type {
                        case .began: continuation.yield(.interrupted)
                        case .ended: continuation.yield(.resumed)
                        @unknown default: break
                        }
                    }
                )
                let routeToken = ObserverToken(
                    center.addObserver(
                        forName: AVAudioSession.routeChangeNotification, object: nil, queue: nil
                    ) { _ in
                        let route = Self.classify(AVAudioSession.sharedInstance().currentRoute)
                        continuation.yield(.routeChanged(route))
                    }
                )
                continuation.onTermination = { _ in
                    center.removeObserver(interruptToken.raw)
                    center.removeObserver(routeToken.raw)
                }
            }
        #else
            return AsyncStream { $0.finish() }
        #endif
    }

    #if os(iOS)
        private struct ObserverToken: @unchecked Sendable {
            let raw: any NSObjectProtocol
            init(_ raw: any NSObjectProtocol) { self.raw = raw }
        }

        private nonisolated static func classify(_ route: AVAudioSessionRouteDescription) -> AudioRoute {
            for output in route.outputs {
                switch output.portType {
                case .headphones, .bluetoothHFP, .bluetoothA2DP, .bluetoothLE, .usbAudio:
                    return .headset
                case .builtInSpeaker:
                    return .speaker
                case .builtInReceiver:
                    return .earpiece
                default:
                    continue
                }
            }
            return .speaker
        }
    #endif
}
