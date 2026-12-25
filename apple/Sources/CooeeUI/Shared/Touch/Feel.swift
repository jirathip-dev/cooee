// What the phone taps back, and when: one short tap for each thing the owner did or needs to know. The system's own
// haptics setting turns them off.
import SwiftUI

enum Feel: Sendable {
    /// A message left.
    case sent
    /// A bot finished its reply.
    case replied
    /// A bot waits for an answer.
    case needsYou
    /// An answer the bot goes ahead with.
    case approved
    case failed
    /// A small choice: a reaction, a pin, a no.
    case picked
    case stopped

    var feedback: SensoryFeedback {
        switch self {
        case .sent: .impact(weight: .light)
        case .replied: .impact(flexibility: .soft, intensity: 0.8)
        case .needsYou: .warning
        case .approved: .success
        case .failed: .error
        case .picked: .selection
        case .stopped: .impact(flexibility: .rigid)
        }
    }
}

/// The last tap. Its count tells two of the same apart.
struct Felt: Equatable, Sendable {
    let feel: Feel
    let count: Int

    static func next(_ feel: Feel, after last: Felt?) -> Felt { Felt(feel: feel, count: (last?.count ?? 0) + 1) }
}

extension View {
    func feels(_ felt: Felt?) -> some View {
        sensoryFeedback(trigger: felt) { _, now in now?.feel.feedback }
    }

    /// Taps when a recording starts, locks and ends.
    func feels(recording phase: VoiceNotePhase) -> some View {
        sensoryFeedback(trigger: phase) { before, now in
            switch (before, now) {
            case (.idle, .holding): .impact(weight: .medium)
            case (.holding, .locked): .impact(flexibility: .rigid)
            case (.holding, .idle), (.locked, .idle): .impact(flexibility: .soft)
            case (_, .untranscribed): .error
            default: nil
            }
        }
    }
}
