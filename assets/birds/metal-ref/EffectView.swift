import SwiftUI

internal struct EffectView: View {
    @Environment(\.look) private var look
    @Environment(\.pictures) private var pictures
    @Environment(\.displayScale) private var displayScale
    internal let effect: Effect
    internal let fps: Int

    internal init(_ effect: Effect, fps: Int? = nil) {
        self.effect = effect
        self.fps = fps ?? Effect.fps
    }

    internal var body: some View {
        if look.moving && !look.still {
            MetalSurface(fps: fps) { view, time in
                MetalCore.shared?.draw(effect, time: time, in: view)
            }
        } else {
            GeometryReader { box in
                let scale = min(displayScale, 2)
                if let frame = pictures.still(effect, points: box.size, scale: scale) {
                    Image(decorative: frame, scale: scale)
                }
            }
        }
    }
}
