// The owner's choice of look, and how the whole window takes it up.
import SwiftUI

/// Light or dark, or whichever the system is in.
enum AppAppearance: String, CaseIterable {
    case system = ""
    case light, dark

    /// Where the choice is kept.
    static let key = "cooee.appearance"

    var title: String {
        switch self {
        case .system: "System"
        case .light: "Light"
        case .dark: "Dark"
        }
    }

    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }
}

extension View {
    /// Shows the window in `choice`, with every sheet open in it.
    @ViewBuilder func appearance(_ choice: AppAppearance) -> some View {
        #if os(iOS)
            background(WindowLook(choice: choice).frame(width: 0, height: 0).accessibilityHidden(true))
        #else
            preferredColorScheme(choice.scheme)
        #endif
    }
}

#if os(iOS)
    /// `preferredColorScheme` leaves an open sheet as it was when the choice goes back to the system's.
    private struct WindowLook: UIViewRepresentable {
        let choice: AppAppearance

        func makeUIView(context: Context) -> Anchor { Anchor() }

        func updateUIView(_ anchor: Anchor, context: Context) {
            anchor.style =
                switch choice {
                case .system: .unspecified
                case .light: .light
                case .dark: .dark
                }
        }

        final class Anchor: UIView {
            var style = UIUserInterfaceStyle.unspecified { didSet { apply() } }

            override func didMoveToWindow() {
                super.didMoveToWindow()
                apply()
            }

            private func apply() {
                guard let window, window.overrideUserInterfaceStyle != style else { return }
                window.overrideUserInterfaceStyle = style
            }
        }
    }
#endif
