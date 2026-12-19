import MetalKit
import SwiftUI

internal struct MetalSurface: View {
    internal let fps: Int
    internal let draw: @MainActor (MTKView, Float) -> Void

    internal var body: some View { SurfaceBridge(fps: fps, draw: draw) }
}

@MainActor
internal final class SurfaceDriver: NSObject, MTKViewDelegate {
    internal var draw: @MainActor (MTKView, Float) -> Void
    private let start = CACurrentMediaTime()
    private var watching: [any NSObjectProtocol] = []
    private var stopped = false
    private var held = false

    internal init(draw: @escaping @MainActor (MTKView, Float) -> Void) { self.draw = draw }

    internal func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

    internal func draw(in view: MTKView) { draw(view, Float(CACurrentMediaTime() - start)) }

    internal func made(_ view: MTKView, fps: Int) -> MTKView {
        view.device = MetalCore.shared?.device
        view.colorPixelFormat = .bgra8Unorm
        view.framebufferOnly = true
        pace(view, fps: fps)
        view.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        view.delegate = self
        watching = Self.pauses.map { name, paused in
            let center = NotificationCenter.default
            return center.addObserver(forName: name, object: nil, queue: .main) { [weak view, weak self] _ in
                MainActor.assumeIsolated {
                    let held = paused(view)
                    self?.held = held
                    view?.isPaused = held || self?.stopped == true
                }
            }
        }
        return view
    }

    internal func pace(_ view: MTKView, fps: Int) {
        stopped = fps <= 0
        view.preferredFramesPerSecond = max(fps, 1)
        view.isPaused = stopped || held
    }

    isolated deinit { watching.forEach(NotificationCenter.default.removeObserver) }
}

#if os(iOS)
    extension SurfaceDriver {
        fileprivate static let pauses: [(Notification.Name, @MainActor (MTKView?) -> Bool)] = [
            (UIApplication.willResignActiveNotification, { _ in true }),
            (UIApplication.didBecomeActiveNotification, { _ in false }),
        ]
    }

    private struct SurfaceBridge: UIViewRepresentable {
        fileprivate let fps: Int
        fileprivate let draw: @MainActor (MTKView, Float) -> Void

        fileprivate func makeCoordinator() -> SurfaceDriver { SurfaceDriver(draw: draw) }

        fileprivate func makeUIView(context: Context) -> MTKView {
            let view = context.coordinator.made(MTKView(), fps: fps)
            view.isOpaque = false
            view.contentScaleFactor = min(context.environment.displayScale, 2)
            return view
        }

        fileprivate func updateUIView(_ view: MTKView, context: Context) {
            context.coordinator.draw = draw
            context.coordinator.pace(view, fps: fps)
        }
    }
#else
    extension SurfaceDriver {
        fileprivate static let pauses: [(Notification.Name, @MainActor (MTKView?) -> Bool)] = [
            (
                NSWindow.didChangeOcclusionStateNotification,
                { !($0?.window?.occlusionState.contains(.visible) ?? false) }
            )
        ]
    }

    private struct SurfaceBridge: NSViewRepresentable {
        fileprivate let fps: Int
        fileprivate let draw: @MainActor (MTKView, Float) -> Void

        fileprivate func makeCoordinator() -> SurfaceDriver { SurfaceDriver(draw: draw) }

        fileprivate func makeNSView(context: Context) -> MTKView {
            let view = context.coordinator.made(MTKView(), fps: fps)
            view.layer?.isOpaque = false
            return view
        }

        fileprivate func updateNSView(_ view: MTKView, context: Context) {
            context.coordinator.draw = draw
            context.coordinator.pace(view, fps: fps)
        }
    }
#endif
