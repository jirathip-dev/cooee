// A group's birds: close together in a list, side by side over its chat, and small beside a name.
import CooeeFFI
import SwiftUI

/// A group's first birds in a `size` square: the first bot on top, the next two under it.
struct StackedBirds: View {
    let seats: [Seated]
    let size: CGFloat

    var body: some View {
        let shown = Array(seats.prefix(3))
        let two = shown.count < 3
        let bird = size * (two ? 0.62 : 0.52)
        ZStack {
            ForEach(Array(shown.enumerated()), id: \.element.id) { index, seat in
                PortraitView(bird: seat.bird, height: bird, still: true)
                    .position(shown.count == 1 ? CGPoint(x: size / 2, y: size / 2) : spot(index, two: two))
                    .zIndex(index == 0 ? 1 : 0)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    private func spot(_ index: Int, two: Bool) -> CGPoint {
        let at: [(CGFloat, CGFloat)] = two ? [(0.34, 0.34), (0.68, 0.66)] : [(0.5, 0.29), (0.26, 0.7), (0.74, 0.7)]
        return CGPoint(x: size * at[index].0, y: size * at[index].1)
    }
}

/// The birds over a group's chat: the first in the middle, and the one with the turn always among them.
struct GroupPortraits: View {
    let seats: [Seated]
    let height: CGFloat
    var taking: String?
    var waits = false
    var cue: BirdCue = .rest

    /// Left, middle, right.
    static func shown(_ seats: [Seated], taking: String?) -> [Seated] {
        var three = Array(seats.prefix(3))
        if let last = seats.first(where: { $0.id == taking }), three.count == 3, !three.contains(last) { three[2] = last }
        return three.count == 3 ? [three[1], three[0], three[2]] : three
    }

    var body: some View {
        let birds = Self.shown(seats, taking: taking)
        HStack(alignment: .bottom, spacing: -height * 0.1) {
            ForEach(Array(birds.enumerated()), id: \.element.id) { index, seat in
                let middle = index == 1 && birds.count == 3
                PortraitView(
                    bird: seat.bird, mood: seat.id != taking ? .idle : waits ? .needsYou : .working,
                    height: height * (middle ? 0.94 : 0.72), interactive: true, cue: cue
                )
                .zIndex(middle ? 1 : 0)
            }
        }
        .frame(height: height, alignment: .bottom)
    }
}

/// Who speaks, over what they say.
struct SpeakerRow: View {
    @Environment(\.look) private var look
    let seat: Seated

    var body: some View {
        HStack(spacing: 6) {
            PortraitView(bird: seat.bird, height: 20, still: true)
            Text(seat.name).ui(13, .semibold, look).foregroundStyle(look.palette.foreground)
        }
        .padding(.leading, 2)
        .padding(.bottom, -9)
        .accessibilityElement(children: .combine)
    }
}

/// Whose turn it is and what they do, over the message field.
struct GroupActivity: View {
    @Environment(\.look) private var look
    let chat: ChatModel

    var body: some View {
        if let taking = chat.taking, let seat = chat.seat(taking.member) {
            let waits = chat.turn.state == "blocked"
            HStack(spacing: 9) {
                PortraitView(
                    bird: seat.bird, mood: waits ? .needsYou : .thinking, height: 22, cue: taking.doing.isEmpty ? .rest : .peck)
                Text(Self.words(taking, name: seat.name, waits: waits))
                    .ui(15, .regular, look).foregroundStyle(look.palette.mute).lineLimit(1)
                Spacer(minLength: 4)
            }
            .frame(height: 34)
            .accessibilityElement(children: .combine)
        }
    }

    static func words(_ taking: RoomTurn, name: String, waits: Bool) -> String {
        if waits { return "Waiting for you" }
        return taking.doing.isEmpty ? "\(name) is replying…" : "\(name) · \(taking.doing)"
    }
}
