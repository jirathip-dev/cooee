// Live platform icon switcher for the four 3D bird app icons (Galah, Cockatoo, Budgie, Wren).
import CooeeUI
import SwiftUI
import UIKit

@MainActor
internal enum AppIconLive {
    internal static func apply(_ choice: AppIconChoice) {
        guard UIApplication.shared.supportsAlternateIcons else { return }
        let target = choice.alternateIconName
        guard UIApplication.shared.alternateIconName != target else { return }
        Task { try? await UIApplication.shared.setAlternateIconName(target) }
    }
}
