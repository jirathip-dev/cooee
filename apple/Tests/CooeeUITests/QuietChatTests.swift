import CooeeFFI
import Foundation
import SwiftUI
import Testing

@testable import CooeeUI

@Test func tappingTheMicAndHoldingItAreExclusive() {
    var button = MicPress()
    let first = button.begin()
    let duplicate = button.begin()
    let tap = button.end(travel: 2)
    let lateTimer = button.beginRecording()
    #expect(first && !duplicate)
    #expect(tap == .dictate)
    #expect(!lateTimer)

    _ = button.begin()
    button.move(travel: 36)
    let drift = button.beginRecording()
    let back = button.end(travel: 1)
    #expect(!drift)
    #expect(back == .cancel)

    _ = button.begin()
    let recording = button.beginRecording()
    let twice = button.beginRecording()
    button.move(travel: 60)
    let hold = button.end(travel: 60)
    let interrupted = button.end(travel: 0)
    #expect(recording && !twice)
    #expect(hold == .note)
    #expect(interrupted == .cancel)
}

@Test func onlyAnActualNewFinishedReplyLands() {
    var tracker = ReplyTracker()
    tracker.observe(.init(state: "done", reply: 11))
    #expect(tracker.landing == nil)
    for state in ["blocked", "error", "ended", "unconnected", "limited"] {
        tracker.observe(.init(state: "working", reply: 11))
        tracker.observe(.init(state: state, reply: 12))
        #expect(tracker.landing == nil)
    }
    tracker.observe(.init(state: "working", reply: 11))
    tracker.observe(.init(state: "done", reply: 11))
    #expect(tracker.landing == nil)
    tracker.observe(.init(state: "working", reply: 11))
    tracker.stop()
    tracker.observe(.init(state: "done", reply: 12))
    #expect(tracker.landing == nil)
    tracker.observe(.init(state: "working", reply: 12))
    tracker.observe(.init(state: "done", reply: 13, failed: true))
    #expect(tracker.landing == nil)
    tracker.observe(.init(state: "working", reply: 13))
    tracker.observe(.init(state: "working", reply: 14))
    tracker.observe(.init(state: "done", reply: 14))
    #expect(tracker.landing == 14)
    tracker.stop()
    tracker.observe(.init(state: "done", reply: 14))
    #expect(tracker.landing == nil)
}

@Test @MainActor func fallbackSheetsCoverEveryPaintInBothAppearances() throws {
    #expect(AppAppearance.allCases.map(\.rawValue) == ["light", "dark"])
    for night in [true, false] {
        var indices = Set<UInt8>()
        for species in [BirdSpecies.galah, .cockatoo, .budgie, .wren, .kookaburra] {
            for paint in UInt8(0)...3 {
                let bird = PersonaBird(species: species, colorway: paint)
                let image = try #require(PortraitSheet.image(bird, night: night))
                #expect(image.width == 256 && image.height == 256)
                indices.insert(bird.portrait(dark: night).index)
            }
        }
        #expect(indices.count == 20)
    }
}

@Test @MainActor func homeCompletionIsClearedOnDisconnect() async {
    let app = AppModel(service: FixtureService())
    #expect(!app.hasLoadedHome)
    await app.refresh()
    #expect(app.hasLoadedHome)
    app.unpair()
    #expect(!app.hasLoadedHome)
}
