import MetalKit

extension MetalCore {
    internal struct Layout: Equatable, Sendable {
        internal let size: Int
        internal let offsets: [String: Int]
    }

    internal static func pipeline(_ fragment: String, device: any MTLDevice, library: any MTLLibrary)
        -> (state: any MTLRenderPipelineState, layout: Layout)?
    {
        let described = MTLRenderPipelineDescriptor()
        described.vertexFunction = library.makeFunction(name: "fullscreenVertex")
        described.fragmentFunction = library.makeFunction(name: fragment)
        described.colorAttachments[0].pixelFormat = .bgra8Unorm
        var reflection: MTLRenderPipelineReflection?
        guard described.fragmentFunction != nil,
            let state = try? device.makeRenderPipelineState(
                descriptor: described, options: [.bindingInfo, .bufferTypeInfo], reflection: &reflection),
            let binding = reflection?.fragmentBindings.first(where: { $0.index == 0 }) as? any MTLBufferBinding
        else { return nil }
        let members = binding.bufferStructType?.members ?? []
        let offsets = Dictionary(uniqueKeysWithValues: members.map { ($0.name, $0.offset) })
        return (state, Layout(size: binding.bufferDataSize, offsets: offsets))
    }

    internal static func picture(_ texture: any MTLTexture) -> CGImage? {
        let width = texture.width
        let height = texture.height
        let row = width * 4
        var bytes = [UInt8](repeating: 0, count: row * height)
        texture.getBytes(&bytes, bytesPerRow: row, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        let info = CGBitmapInfo(
            rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        guard let provider = CGDataProvider(data: Data(bytes) as CFData) else { return nil }
        return CGImage(
            width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: row,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info, provider: provider, decode: nil,
            shouldInterpolate: true, intent: .defaultIntent)
    }
}

extension MTKView {
    @MainActor internal var scale: Float {
        Float(bounds.width > 0 ? drawableSize.width / bounds.width : 2)
    }
}

extension MetalCore {
    internal static func clearing(_ texture: any MTLTexture) -> MTLRenderPassDescriptor {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        pass.colorAttachments[0].storeAction = .store
        return pass
    }
}
