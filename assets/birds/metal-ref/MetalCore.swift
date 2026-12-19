import CooeeCore
import MetalKit

internal struct Drawn: Sendable {
    internal let image: CGImage
    internal let gpuSeconds: Double?
}

internal final class MetalCore: Sendable {
    internal static let shared: MetalCore? = Bundle.main.bundleURL.pathExtension == "appex" ? nil : MetalCore()
    internal static let birdFragment = "birdFragment"

    internal let device: any MTLDevice
    private let queue: any MTLCommandQueue
    private let library: any MTLLibrary
    private let pipelines: [String: any MTLRenderPipelineState]
    private let layouts: [String: Layout]

    private init?() {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue(),
            let library = try? device.makeDefaultLibrary(bundle: .module)
        else { return nil }
        var pipelines: [String: any MTLRenderPipelineState] = [:]
        var layouts: [String: Layout] = [:]
        for fragment in [Effect.fragment, Self.birdFragment] {
            guard let made = Self.pipeline(fragment, device: device, library: library) else { return nil }
            pipelines[fragment] = made.state
            layouts[fragment] = made.layout
        }
        (self.device, self.queue, self.library) = (device, queue, library)
        (self.pipelines, self.layouts) = (pipelines, layouts)
    }

    internal var functionNames: [String] { library.functionNames }

    internal func layout(of fragment: String) -> Layout? { layouts[fragment] }

    @MainActor
    internal func draw(_ effect: Effect, time: Float, in view: MTKView) {
        var uniforms = effect.uniforms(pixels: view.drawableSize, time: time, scale: view.scale)
        present(Effect.fragment, &uniforms, in: view)
    }

    @MainActor
    internal func draw(_ bird: BirdLook, _ frame: BirdFrame, dark: Bool, in view: MTKView) {
        let pixels = SIMD2(Float(view.drawableSize.width), Float(view.drawableSize.height))
        var uniforms = frame.uniforms(bird, dark: dark, pixels: pixels)
        present(Self.birdFragment, &uniforms, in: view)
    }

    internal func image(_ effect: Effect, time: Float, pixels: CGSize, scale: Float = 2) -> Drawn? {
        var uniforms = effect.uniforms(pixels: pixels, time: time, scale: scale)
        return offscreen(Effect.fragment, &uniforms, pixels: pixels)
    }

    internal func image(_ bird: BirdLook, _ frame: BirdFrame, dark: Bool, pixels: Int) -> Drawn? {
        var uniforms = frame.uniforms(bird, dark: dark, pixels: SIMD2(Float(pixels), Float(pixels)))
        return offscreen(Self.birdFragment, &uniforms, pixels: CGSize(width: pixels, height: pixels))
    }

    @MainActor
    private func present<Uniforms: BitwiseCopyable>(_ fragment: String, _ uniforms: inout Uniforms, in view: MTKView) {
        guard let pass = view.currentRenderPassDescriptor, let drawable = view.currentDrawable,
            let buffer = encode(fragment, &uniforms, pass: pass)
        else { return }
        buffer.present(drawable)
        buffer.commit()
    }

    private func offscreen<Uniforms: BitwiseCopyable>(_ fragment: String, _ uniforms: inout Uniforms, pixels: CGSize)
        -> Drawn?
    {
        let described = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm, width: Int(pixels.width), height: Int(pixels.height), mipmapped: false)
        described.usage = [.renderTarget]
        described.storageMode = .shared
        guard pixels.width >= 1, pixels.height >= 1, let texture = device.makeTexture(descriptor: described),
            let buffer = encode(fragment, &uniforms, pass: Self.clearing(texture))
        else { return nil }
        buffer.commit()
        buffer.waitUntilCompleted()
        guard buffer.status == .completed, let image = Self.picture(texture) else { return nil }
        let seconds = buffer.gpuEndTime - buffer.gpuStartTime
        return Drawn(image: image, gpuSeconds: seconds > 0 ? seconds : nil)
    }

    private func encode<Uniforms: BitwiseCopyable>(
        _ fragment: String, _ uniforms: inout Uniforms, pass: MTLRenderPassDescriptor
    )
        -> (any MTLCommandBuffer)?
    {
        guard let pipeline = pipelines[fragment], let buffer = queue.makeCommandBuffer(),
            let encoder = buffer.makeRenderCommandEncoder(descriptor: pass)
        else { return nil }
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentBytes(&uniforms, length: MemoryLayout<Uniforms>.stride, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        return buffer
    }
}
