import CooeeCore
import SwiftUI

internal struct Effect: Hashable, Sendable {
    internal static let fragment = "waveformFragment"
    internal static let fps = 30
    internal static let stillTime: Float = 1.6

    internal var colorA: SIMD4<Float> = .zero
    internal var colorB: SIMD4<Float> = .zero
    internal var params: SIMD4<Float> = .zero

    internal static func waveform(_ bird: BirdLook, level: Float, dark: Bool) -> Effect {
        let colors = bird.colors
        return Effect(
            colorA: SIMD4(colors.crest, 1), colorB: SIMD4(colors.body, 1),
            params: SIMD4(0, 0, min(max(level, 0), 1), dark ? 1 : 0))
    }

    internal func uniforms(pixels: CGSize, time: Float, scale: Float) -> EffectUniforms {
        EffectUniforms(
            resolution: SIMD2(Float(pixels.width), Float(pixels.height)), time: time, scale: scale, colorA: colorA,
            colorB: colorB, params: params)
    }
}
