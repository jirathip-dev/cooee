// Shared chrome for Settings v2, Persona Panel, Agent Picker, Rules and Pairing: honors Modern (Liquid Glass),
// Terminal (mono, ruled, bracketed) and Scene (parchment & wood) across dark and light palettes.
import CoreImage.CIFilterBuiltins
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
                        Text(look.mode == .terminal ? "— \(title.uppercased())" : title)
                            .ui(13, .semibold, look)
                            .foregroundStyle(look.palette.mute)
                    }
                    Spacer()
                    if let trailing, let trailingAction {
                        Button(action: trailingAction) {
                            Text(look.mode == .terminal ? "[\(trailing)]" : trailing)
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
            .fill(look.mode == .terminal ? look.palette.mute.opacity(0.4) : look.palette.line)
            .frame(height: 1)
            .padding(.leading, inset)
    }
}

/// Pill action button adapting to Modern (Liquid Glass or tinted fill), Terminal (`[label]`), and Scene.
internal struct ActionPill: View {
    @Environment(\.look) private var look
    let title: String
    var symbol: String?
    var tint: Color?
    var prominent = false
    var disabled = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 5) {
                if let symbol, look.mode != .terminal {
                    Image(systemName: symbol).font(.system(size: 13, weight: .semibold))
                }
                Text(look.mode == .terminal ? "[\(title)]" : title)
                    .ui(13, .semibold, look)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
            }
            .foregroundStyle(foregroundColor)
            .padding(.horizontal, look.mode == .terminal ? 6 : 12)
            .padding(.vertical, 7)
            .background { backgroundView }
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .opacity(disabled ? 0.45 : 1)
    }

    private var foregroundColor: Color {
        if look.mode == .terminal { return tint ?? look.palette.lead }
        if prominent { return .white }
        return tint ?? look.palette.foreground
    }

    @ViewBuilder private var backgroundView: some View {
        let shape = RoundedRectangle(cornerRadius: look.radius(14))
        if look.mode == .terminal {
            Color.clear
        } else if prominent {
            shape.fill(tint ?? look.palette.lead)
        } else {
            Color.clear.surface(look, radius: 14, interactive: true)
        }
    }
}

/// Small tinted status pill (e.g. `default`, `This device`, `needs sign-in`, `maple`).
internal struct BadgePill: View {
    @Environment(\.look) private var look
    let text: String
    let tone: Color

    var body: some View {
        Text(look.mode == .terminal ? "[\(text)]" : text)
            .ui(11, .semibold, look)
            .lineLimit(1)
            .fixedSize(horizontal: true, vertical: false)
            .foregroundStyle(tone)
            .padding(.horizontal, look.mode == .terminal ? 2 : 8)
            .padding(.vertical, 3)
            .background {
                if look.mode != .terminal {
                    Capsule().fill(tone.opacity(look.palette.dark ? 0.18 : 0.12))
                }
            }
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

/// Crisp QR code rendered via CoreImage with zero blur interpolation.
internal struct QRCodeView: View {
    let text: String
    var size: CGFloat = 180

    var body: some View {
        Group {
            if let cg = Self.generate(text) {
                Image(decorative: cg, scale: 1)
                    .interpolation(.none)
                    .resizable()
                    .scaledToFit()
            } else {
                Rectangle().fill(.white)
            }
        }
        .frame(width: size, height: size)
        .padding(12)
        .background(.white, in: RoundedRectangle(cornerRadius: 14))
    }

    private static func generate(_ string: String) -> CGImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(string.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage else { return nil }
        let scaled = output.transformed(by: CGAffineTransform(scaleX: 8, y: 8))
        return CIContext().createCGImage(scaled, from: scaled.extent)
    }
}

/// Formatting helpers for rule dates and usage window reset countdowns.
internal enum PanelDates {
    static func shortDate(_ ms: UInt64) -> String {
        guard ms > 0 else { return "" }
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        return date.formatted(.dateTime.day().month(.abbreviated))
    }

    static func resetLabel(_ ms: UInt64?, now: Date = .now) -> String? {
        guard let ms, ms > 0 else { return nil }
        let secs = Int(Double(ms) / 1000 - now.timeIntervalSince1970)
        guard secs > 0 else { return "resets soon" }
        let days = secs / 86400
        let hours = (secs % 86400) / 3600
        let mins = (secs % 3600) / 60
        if days > 0 { return "resets in \(days)d \(hours)h" }
        if hours > 0 { return "resets in \(hours)h \(mins)m" }
        return "resets in \(max(1, mins))m"
    }
}

/// ScrollView live; top-aligned clipped frame when `look.still` so `ImageRenderer` renders its content.
internal struct StillScroll<Content: View>: View {
    @Environment(\.look) private var look
    let axes: Axis.Set
    @ViewBuilder let content: () -> Content

    init(_ axes: Axis.Set = .vertical, @ViewBuilder content: @escaping () -> Content) {
        self.axes = axes
        self.content = content
    }

    var body: some View {
        if look.still {
            if axes == .vertical {
                Color.clear.overlay(alignment: .topLeading) { content() }.clipped()
            } else {
                content().frame(maxWidth: .infinity, alignment: .leading).clipped()
            }
        } else {
            ScrollView(axes) { content() }.scrollIndicators(.hidden)
        }
    }
}

/// TextField live; placeholder/value text when `look.still` so `ImageRenderer` draws cleanly without AppKit placeholders.
internal struct StillField: View {
    @Environment(\.look) private var look
    let placeholder: String
    @Binding var text: String
    var fontSize: CGFloat = 15
    var onSubmit: () -> Void = {}

    var body: some View {
        if look.still {
            Text(text.isEmpty ? placeholder : text)
                .ui(fontSize, .regular, look)
                .foregroundStyle(text.isEmpty ? look.palette.mute : look.palette.foreground)
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(placeholder, text: $text)
                .textFieldStyle(.plain)
                .ui(fontSize, .regular, look)
                .foregroundStyle(look.palette.foreground)
                .onSubmit(onSubmit)
        }
    }
}
