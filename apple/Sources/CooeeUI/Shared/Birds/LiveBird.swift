// The live bird & voice waveform: a `CAMetalLayer` the Rust `BirdStage` draws on, each frame from
// the display link, 60 fps while it acts or reacts to a touch and 20 while it idles.
import CooeeFFI
import QuartzCore
import SwiftUI

internal enum StageMode {
    case bird
    case waveform
}

internal struct BirdTouchSignal: Equatable {
    let id: UInt64
    let kind: BirdTouchKind
}

/// Weak proxy target for `CADisplayLink` so the display link never strongly retains `BirdDriver`.
/// If `target` is deallocated without an explicit `stop()`, the next tick self-invalidates the link.
@MainActor
internal final class DisplayLinkProxy: NSObject {
    weak var target: BirdDriver?

    init(target: BirdDriver) {
        self.target = target
        super.init()
    }

    @objc func tick(_ link: CADisplayLink) {
        guard let target else {
            link.invalidate()
            return
        }
        target.tick(link)
    }
}

/// Drives one Rust `BirdStage` (bird or voice waveform) from the display link.
@MainActor
internal final class BirdDriver {
    let layer = CAMetalLayer()
    let mode: StageMode
    var frame: StageFrame
    private var stage: BirdStage?
    private var started = CACurrentMediaTime()
    private var link: CADisplayLink?
    private var scale: Float = 2
    private var cue: BirdCue = .rest
    private var lastTouchId: UInt64 = 0
    private var touchBoostUntil: CFTimeInterval = 0

    internal var isRunning: Bool { link != nil }

    init(frame: StageFrame, mode: StageMode = .bird) {
        self.frame = frame
        self.mode = mode
        layer.isOpaque = false
        layer.pixelFormat = .bgra8Unorm
    }

    isolated deinit {
        stop()
    }

    func makeProxy() -> DisplayLinkProxy {
        DisplayLinkProxy(target: self)
    }

    func resize(_ size: CGSize, scale: CGFloat) {
        guard size.width > 0, size.height > 0 else { return }
        self.scale = Float(scale)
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

    func update(_ next: StageFrame, touch: BirdTouchSignal? = nil, cue: BirdCue = .rest) {
        let elapsed = Float(CACurrentMediaTime() - started)
        frame = next
        frame.elapsedSecs = elapsed
        if self.cue != cue {
            self.cue = cue
            touchBoostUntil = CACurrentMediaTime() + 1.7
        }
        if let touch, touch.id != lastTouchId {
            lastTouchId = touch.id
            stage?.touch(touch: touch.kind, elapsedSecs: elapsed)
            touchBoostUntil = CACurrentMediaTime() + 1.2
        }
        updateRate()
    }

    private func updateRate() {
        guard let link else { return }
        let now = CACurrentMediaTime()
        let fast =
            mode == .waveform
            || (frame.mood != .idle && frame.mood != .sleeping)
            || frame.audioLevel > 0.02 || cue == .waiting || cue == .peck
            || now < touchBoostUntil
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: fast ? 60 : 20, preferred: fast ? 60 : 20)
    }

    func attach(_ link: CADisplayLink) {
        self.link?.invalidate()
        self.link = link
        updateRate()
        link.add(to: .main, forMode: .common)
    }

    func tick(_ link: CADisplayLink) {
        frame.elapsedSecs = Float(CACurrentMediaTime() - started)
        switch mode {
        case .bird:
            _ = stage?.drawCued(frame: frame, cue: cue)
        case .waveform:
            _ = stage?.drawWaveform(frame: frame, scale: scale)
        }
        if touchBoostUntil > 0, CACurrentMediaTime() >= touchBoostUntil {
            touchBoostUntil = 0
            updateRate()
        }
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

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard let driver else { return }
            if window != nil {
                let proxy = driver.makeProxy()
                driver.attach(CADisplayLink(target: proxy, selector: #selector(DisplayLinkProxy.tick)))
                if bounds.width > 0, bounds.height > 0 {
                    driver.resize(bounds.size, scale: window?.screen.scale ?? 2)
                }
            } else {
                driver.stop()
            }
        }
    }

    internal struct LiveBird: UIViewRepresentable {
        let frame: StageFrame
        let size: CGFloat
        var mode: StageMode = .bird
        var touch: BirdTouchSignal? = nil
        var cue: BirdCue = .rest

        func makeUIView(context: Context) -> BirdLayerView {
            let view = BirdLayerView()
            let driver = BirdDriver(frame: frame, mode: mode)
            view.driver = driver
            view.layer.addSublayer(driver.layer)
            return view
        }

        func updateUIView(_ view: BirdLayerView, context: Context) { view.driver?.update(frame, touch: touch, cue: cue) }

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
                let proxy = driver.makeProxy()
                driver.attach(displayLink(target: proxy, selector: #selector(DisplayLinkProxy.tick)))
            } else {
                driver.stop()
            }
        }
    }

    internal struct LiveBird: NSViewRepresentable {
        let frame: StageFrame
        let size: CGFloat
        var mode: StageMode = .bird
        var touch: BirdTouchSignal? = nil
        var cue: BirdCue = .rest

        func makeNSView(context: Context) -> BirdLayerView {
            let view = BirdLayerView()
            view.wantsLayer = true
            let driver = BirdDriver(frame: frame, mode: mode)
            view.driver = driver
            view.layer?.addSublayer(driver.layer)
            return view
        }

        func updateNSView(_ view: BirdLayerView, context: Context) { view.driver?.update(frame, touch: touch, cue: cue) }

        static func dismantleNSView(_ view: BirdLayerView, coordinator: ()) { view.driver?.stop() }
    }
#endif
