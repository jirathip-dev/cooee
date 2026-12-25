// The screens draw their own Back button, and iOS turns its swipe back off with the navigation bar. This turns it on:
// from the edge, and from anywhere below the bird that doesn't scroll sideways.
import SwiftUI

extension View {
    @ViewBuilder func swipesBack() -> some View {
        #if os(iOS)
            background(SwipeBack().frame(width: 0, height: 0).accessibilityHidden(true))
        #else
            self
        #endif
    }
}

#if os(iOS)
    private struct SwipeBack: UIViewControllerRepresentable {
        func makeUIViewController(context: Context) -> Host { Host() }
        func updateUIViewController(_ host: Host, context: Context) {}

        final class Host: UIViewController {
            private var rules: [SwipeRule] = []

            override func viewDidAppear(_ animated: Bool) {
                super.viewDidAppear(animated)
                guard let stack = navigationController else { return }
                let edge = stack.interactivePopGestureRecognizer.map { SwipeRule($0, in: stack, from: 0) }
                let anywhere = stack.interactiveContentPopGestureRecognizer.map { SwipeRule($0, in: stack, from: 120) }
                rules = [edge, anywhere].compactMap(\.self)
            }

            override func viewWillDisappear(_ animated: Bool) {
                super.viewWillDisappear(animated)
                rules.forEach { $0.leave() }
                rules = []
            }
        }
    }

    private final class SwipeRule: NSObject, UIGestureRecognizerDelegate {
        private weak var swipe: UIGestureRecognizer?
        private weak var system: (any UIGestureRecognizerDelegate)?
        private weak var stack: UINavigationController?
        /// How far under the status bar a swipe may start: the bird above is there to be petted.
        private let top: CGFloat

        init(_ swipe: UIGestureRecognizer, in stack: UINavigationController, from top: CGFloat) {
            self.swipe = swipe
            self.stack = stack
            self.top = top
            system = swipe.delegate
            super.init()
            swipe.delegate = self
        }

        func leave() { if swipe?.delegate === self { swipe?.delegate = system } }

        func gestureRecognizerShouldBegin(_ swipe: UIGestureRecognizer) -> Bool {
            guard let stack else { return false }
            return stack.viewControllers.count > 1 && stack.transitionCoordinator == nil
        }

        func gestureRecognizer(_ swipe: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            guard top > 0, let view = swipe.view else { return true }
            return touch.location(in: view).y > view.safeAreaInsets.top + top
        }

        func gestureRecognizer(
            _ swipe: UIGestureRecognizer, shouldRequireFailureOf other: UIGestureRecognizer
        ) -> Bool {
            guard top > 0, let scroll = other.view as? UIScrollView, other === scroll.panGestureRecognizer else { return false }
            return scroll.contentSize.width > scroll.bounds.width
        }
    }
#endif
