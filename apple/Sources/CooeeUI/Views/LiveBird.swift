// The live bird: a `CAMetalLayer` the Rust `BirdStage` draws on, each frame from the display link, 60 fps while it
// acts and 20 while it idles (low-power throttling).
import CooeeFFI
import QuartzCore
import SwiftUI

/// Drives one stage from the display link.
@MainActor
internal final class BirdDriver: NSObject {
    let layer = CAMetalLayer()
    var frame: StageFrame
    private var stage: BirdStage?
    private var started = CACurrentMediaTime()
    private var link: CADisplayLink?

    init(frame: StageFrame) {
        self.frame = frame
        super.init()
        layer.isOpaque = false
        layer.pixelFormat = .bgra8Unorm
    }

    func resize(_ size: CGSize, scale: CGFloat) {
        guard size.width > 0, size.height > 0 else { return }
        let px = (UInt32(max(1, size.width * scale)), UInt32(max(1, size.height * scale)))
        layer.contentsScale = scale
        layer.drawableSize = CGSize(width: Int(px.0), height: Int(px.1))
        if let stage {
            stage.resize(width: px.0, height: px.1)
        } else {
            let address = UInt64(UInt(bitPattern: Unmanaged.passUnretained(layer).toOpaque()))
            stage = try? BirdStage(layer: address, width: px.0, height: px.1)
        }
    }

    func update(_ next: StageFrame) {
        let elapsed = frame.elapsedSecs
        frame = next
        frame.elapsedSecs = elapsed
        updateRate()
    }

    private func updateRate() {
        guard let link else { return }
        let fast = frame.mood != .idle && frame.mood != .sleeping
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: fast ? 60 : 20, preferred: fast ? 60 : 20)
    }

    func attach(_ link: CADisplayLink) {
        self.link?.invalidate()
        self.link = link
        updateRate()
        link.add(to: .main, forMode: .common)
    }

    @objc func tick(_ link: CADisplayLink) {
        frame.elapsedSecs = Float(CACurrentMediaTime() - started)
        _ = stage?.draw(frame: frame)
    }

    func stop() {
        link?.invalidate()
        link = nil
    }
}

#if os(iOS)
    internal final class BirdLayerView: UIView {
        var driver: BirdDriver?

        override func layoutSubviews() {
            super.layoutSubviews()
            guard let driver else { return }
            driver.layer.frame = bounds
            driver.resize(bounds.size, scale: window?.screen.scale ?? 2)
        }
    }

    internal struct LiveBird: UIViewRepresentable {
        let frame: StageFrame
        let size: CGFloat

        func makeUIView(context: Context) -> BirdLayerView {
            let view = BirdLayerView()
            let driver = BirdDriver(frame: frame)
            view.driver = driver
            view.layer.addSublayer(driver.layer)
            driver.attach(CADisplayLink(target: driver, selector: #selector(BirdDriver.tick)))
            return view
        }

        func updateUIView(_ view: BirdLayerView, context: Context) { view.driver?.update(frame) }

        static func dismantleUIView(_ view: BirdLayerView, coordinator: ()) { view.driver?.stop() }
    }
#else
    internal final class BirdLayerView: NSView {
        var driver: BirdDriver?

        override func layout() {
            super.layout()
            guard let driver else { return }
            driver.layer.frame = bounds
            driver.resize(bounds.size, scale: window?.backingScaleFactor ?? 2)
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard let driver else { return }
            if window != nil {
                driver.attach(displayLink(target: driver, selector: #selector(BirdDriver.tick)))
            } else {
                driver.stop()
            }
        }
    }

    internal struct LiveBird: NSViewRepresentable {
        let frame: StageFrame
        let size: CGFloat

        func makeNSView(context: Context) -> BirdLayerView {
            let view = BirdLayerView()
            view.wantsLayer = true
            let driver = BirdDriver(frame: frame)
            view.driver = driver
            view.layer?.addSublayer(driver.layer)
            return view
        }

        func updateNSView(_ view: BirdLayerView, context: Context) { view.driver?.update(frame) }

        static func dismantleNSView(_ view: BirdLayerView, coordinator: ()) { view.driver?.stop() }
    }
#endif
