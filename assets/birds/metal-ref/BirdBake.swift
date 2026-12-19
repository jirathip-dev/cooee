import CooeeCore
import SwiftUI

extension MetalCore {
    internal static let portrait = 128
    private static let supersample = 4
    private static let space = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()

    internal func bake(_ bird: BirdLook, _ frame: BirdFrame, dark: Bool, pixels: Int = portrait) -> CGImage? {
        guard let big = image(bird, frame, dark: dark, pixels: pixels * Self.supersample)?.image,
            let tagged = big.copy(colorSpace: Self.space),
            let context = CGContext(
                data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: pixels * 4,
                space: Self.space,
                bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        else { return nil }
        context.interpolationQuality = .high
        context.draw(tagged, in: CGRect(x: 0, y: 0, width: pixels, height: pixels))
        return context.makeImage()
    }
}
