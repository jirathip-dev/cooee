// Composer bar shown while dictating live with Stop and Send controls.
import SwiftUI

/// Composer bar shown while dictating live with Stop and Send controls.
public struct DictationBar: View {
    @Environment(\.look) private var look
    let text: String
    let level: Float
    let stop: () -> Void
    let send: () -> Void

    public init(text: String, level: Float, stop: @escaping () -> Void, send: @escaping () -> Void) {
        self.text = text
        self.level = level
        self.stop = stop
        self.send = send
    }

    public var body: some View {
        HStack(spacing: 10) {
            Button(action: stop) {
                Image(systemName: "stop.fill")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundStyle(look.palette.red)
                    .roundGlass(look, size: 42)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Stop dictating")

            HStack(spacing: 8) {
                Circle()
                    .fill(look.palette.red)
                    .frame(width: 8 + CGFloat(level) * 4, height: 8 + CGFloat(level) * 4)
                Text(text.isEmpty ? "Listening…" : text)
                    .ui(16, .regular, look)
                    .foregroundStyle(text.isEmpty ? look.palette.mute : look.palette.foreground)
                    .lineLimit(3)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .frame(minHeight: 44)
            .surface(look, radius: 22)

            Button(action: send) {
                Image(systemName: "arrow.up")
                    .font(.system(size: 19, weight: .bold))
                    .foregroundStyle(.black)
                    .frame(width: 44, height: 44)
                    .background(look.palette.lead, in: .circle)
            }
            .buttonStyle(.plain)
            .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            .accessibilityLabel("Send dictation")
        }
    }
}
