// Scrolling and typing parts that also draw in a still picture.
import SwiftUI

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
    var weight: Font.Weight = .regular
    var onSubmit: () -> Void = {}

    var body: some View {
        if look.still {
            Text(text.isEmpty ? placeholder : text)
                .ui(fontSize, weight, look)
                .foregroundStyle(text.isEmpty ? look.palette.mute : look.palette.foreground)
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(placeholder, text: $text)
                .textFieldStyle(.plain)
                .ui(fontSize, weight, look)
                .foregroundStyle(look.palette.foreground)
                .onSubmit(onSubmit)
        }
    }
}
