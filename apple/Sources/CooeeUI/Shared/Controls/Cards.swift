// Cards, rows and pages that every feature builds its screens from.
import SwiftUI

/// Centered scrollable page container used across Settings v2 and panel sheets.
internal struct SettingsPage<Content: View>: View {
    @Environment(\.look) private var look
    let maxWidth: CGFloat
    @ViewBuilder let content: () -> Content

    init(maxWidth: CGFloat = 640, @ViewBuilder content: @escaping () -> Content) {
        self.maxWidth = maxWidth
        self.content = content
    }

    var body: some View {
        Group {
            if look.still {
                Color.clear.overlay(alignment: .top) { inner }.clipped()
            } else {
                ScrollView { inner }.scrollIndicators(.hidden)
            }
        }
        .background(Backdrop())
    }

    private var inner: some View {
        VStack(alignment: .leading, spacing: 20) {
            content()
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 16)
        .frame(maxWidth: maxWidth, alignment: .leading)
        .frame(maxWidth: .infinity)
    }
}

/// A page's name, where no bar above it says it.
internal struct PageTitle: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    let title: String

    init(_ title: String) { self.title = title }

    var body: some View {
        if width != .compact {
            Text(title).ui(22, .bold, look).foregroundStyle(look.palette.foreground)
                .accessibilityAddTraits(.isHeader)
        }
    }
}

/// A grouped section with an optional uppercase/muted header and a look-appropriate card container.
internal struct GroupCard<Content: View>: View {
    @Environment(\.look) private var look
    let title: String?
    let trailing: String?
    let trailingAction: (() -> Void)?
    @ViewBuilder let content: () -> Content

    init(
        _ title: String? = nil,
        trailing: String? = nil,
        trailingAction: (() -> Void)? = nil,
        @ViewBuilder content: @escaping () -> Content
    ) {
        self.title = title
        self.trailing = trailing
        self.trailingAction = trailingAction
        self.content = content
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if title != nil || trailing != nil {
                HStack(alignment: .firstTextBaseline) {
                    if let title {
                        Text(title)
                            .ui(13, .semibold, look)
                            .foregroundStyle(look.palette.mute)
                    }
                    Spacer()
                    if let trailing, let trailingAction {
                        Button(action: trailingAction) {
                            Text(trailing)
                                .ui(13, .semibold, look)
                                .foregroundStyle(look.palette.lead)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 4)
            }
            VStack(alignment: .leading, spacing: 0) {
                content()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .surface(look, radius: 18)
        }
    }
}

/// Hairline separator matching the active look.
internal struct Hairline: View {
    @Environment(\.look) private var look
    var inset: CGFloat = 14

    var body: some View {
        Rectangle()
            .fill(look.palette.line)
            .frame(height: 1)
            .padding(.leading, inset)
    }
}

/// Standard settings / panel row with optional leading symbol, title, subtitle, trailing badge and chevron.
internal struct SettingRow: View {
    @Environment(\.look) private var look
    let symbol: String?
    var symbolColor: Color?
    let title: String
    var subtitle: String?
    var badge: (text: String, tone: Color)?
    var chevron = true

    var body: some View {
        HStack(spacing: 12) {
            if let symbol {
                Image(systemName: symbol)
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(symbolColor ?? look.palette.lead)
                    .frame(width: 26)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                if let subtitle, !subtitle.isEmpty {
                    Text(subtitle).ui(13, .regular, look).foregroundStyle(look.palette.mute).lineLimit(2)
                }
            }
            Spacer(minLength: 8)
            if let badge {
                BadgePill(text: badge.text, tone: badge.tone)
            }
            if chevron {
                Image(systemName: "chevron.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(look.palette.mute)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .contentShape(.rect)
    }
}
