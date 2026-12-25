import Foundation

/// Separate a tap from a deliberate hold before starting either recorder.
struct MicPress {
    enum Action { case dictate, note, cancel }
    private var down = false
    private var drifted = false
    private(set) var recording = false

    mutating func begin() -> Bool {
        guard !down else { return false }
        down = true
        return true
    }

    mutating func move(travel: CGFloat) {
        if down && !recording && travel >= 10 { drifted = true }
    }

    mutating func beginRecording() -> Bool {
        guard down && !drifted && !recording else { return false }
        recording = true
        return true
    }

    mutating func end(travel: CGFloat) -> Action {
        defer { self = MicPress() }
        guard down else { return .cancel }
        if recording { return .note }
        return !drifted && travel < 10 ? .dictate : .cancel
    }
}
