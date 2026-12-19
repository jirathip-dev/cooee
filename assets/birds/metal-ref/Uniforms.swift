internal struct EffectUniforms: Sendable {
    internal var resolution: SIMD2<Float>
    internal var time: Float
    internal var scale: Float
    internal var colorA: SIMD4<Float>
    internal var colorB: SIMD4<Float>
    internal var params: SIMD4<Float>
}

internal struct BirdData: Sendable {
    internal var posAndScale = SIMD4<Float>(0, 0, 0, 1)
    internal var bodyAndSeed = SIMD4<Float>.zero
    internal var crestAndKind = SIMD4<Float>.zero
    internal var beakAndPose = SIMD4<Float>.zero
    internal var wingAndFlags = SIMD4<Float>.zero
    internal var motion = SIMD4<Float>.zero
    internal var gaze = SIMD4<Float>.zero
    internal var feel = SIMD4<Float>.zero
    internal var move = SIMD4<Float>.zero
    internal var mood = SIMD4<Float>.zero
    internal var hatch = SIMD4<Float>.zero
    internal var shell = SIMD4<Float>.zero
}

internal struct BirdUniforms: Sendable {
    internal var resolution: SIMD2<Float>
    internal var time: Float
    internal var grain: Float = 0.45
    internal var camera = SIMD4<Float>(0, 0.70, 2.85, 4.05)
    internal var target: SIMD4<Float>
    internal var bird: BirdData
}
