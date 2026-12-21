// Home Screen & Lock Screen widget views and the Siri confirmation snippet (`docs/design/native-surfaces`).
import CooeeFFI
import SwiftUI

internal struct GlanceLine: View {
    @Environment(\.look) private var look
    internal let row: SurfaceRow
    internal var compact = false

    internal var body: some View {
        let palette = look.palette
        HStack(spacing: 8) {
            BirdView(bird: row.bird, mood: row.mood, size: compact ? 22 : 30)
            VStack(alignment: .leading, spacing: 1) {
                Text(row.title).ui(compact ? 13 : 14, .semibold, look).lineLimit(1)
                if !compact {
                    Text(row.detail).ui(13, .regular, look).foregroundStyle(palette.mute).lineLimit(1)
                }
            }
            Spacer(minLength: 4)
            Text(row.trailing).ui(13, .semibold, look).monospacedDigit()
                .foregroundStyle(row.isAlert ? palette.red : palette.cyan)
        }
    }
}

/// Small Home widget: how many items need you, the top ask, and asks/blocked counts.
public struct NeedsSmall: View {
    @Environment(\.look) private var look
    private let glance: SurfaceGlance

    public init(_ glance: SurfaceGlance) { self.glance = glance }

    public var body: some View {
        let palette = look.palette
        VStack(alignment: .leading, spacing: 4) {
            Kicker(text: "Needs you", tint: palette.red)
            Text("\(glance.needs.count)").ui(40, .bold, look)
            Text(glance.top.map { "\($0.name): \($0.detail.lowercasedFirst)" } ?? "")
                .ui(13, .medium, look)
                .lineLimit(2)
            Spacer(minLength: 0)
            Text(glance.counts).ui(12, .regular, look).foregroundStyle(palette.mute)
        }
    }
}

/// Small Home widget: two running turns with elapsed clocks plus overflow count.
public struct RunningSmall: View {
    @Environment(\.look) private var look
    private let glance: SurfaceGlance

    public init(_ glance: SurfaceGlance) { self.glance = glance }

    public var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Kicker(text: "Running", tint: look.palette.cyan)
            ForEach(glance.running.prefix(2)) { GlanceLine(row: $0, compact: true) }
            Spacer(minLength: 0)
            Text(glance.rest).ui(12, .regular, look).foregroundStyle(look.palette.mute)
        }
    }
}

/// Large Home widget: Needs you over Running, each row linking to its thread/ask, plus staleness footer.
public struct GlanceLarge: View {
    @Environment(\.look) private var look
    private let glance: SurfaceGlance
    private let opens: Bool

    public init(_ glance: SurfaceGlance, opens: Bool = true) {
        self.glance = glance
        self.opens = opens
    }

    public var body: some View {
        let palette = look.palette
        VStack(alignment: .leading, spacing: 10) {
            Kicker(text: "Needs you · \(glance.needs.count)", tint: palette.red)
            ForEach(glance.needs.prefix(3)) { line($0) }
            Rectangle().fill(palette.line).frame(height: 1)
            Kicker(text: "Running · \(glance.running.count)", tint: palette.cyan)
            ForEach(glance.running.prefix(3)) { line($0) }
            Spacer(minLength: 0)
            Text(glance.asOf).ui(12, .regular, look).foregroundStyle(palette.mute)
        }
    }

    @ViewBuilder private func line(_ row: SurfaceRow) -> some View {
        if opens {
            Link(destination: row.url) { GlanceLine(row: row) }
        } else {
            GlanceLine(row: row)
        }
    }
}

/// Circular Lock Screen widget (`3 NEED`).
public struct LockCircle: View {
    @Environment(\.look) private var look
    private let count: Int

    public init(_ count: Int) { self.count = count }

    public var body: some View {
        VStack(spacing: 0) {
            Text("\(count)").ui(24, .bold, look)
            Text("NEED").ui(9, .bold, look).foregroundStyle(look.palette.red)
        }
    }
}

/// Rectangular Lock Screen widget: top ask, opens on tap.
public struct LockRect: View {
    @Environment(\.look) private var look
    private let row: SurfaceRow?

    public init(_ row: SurfaceRow?) { self.row = row }

    public var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(row?.title ?? "").ui(14, .bold, look)
            Text(row?.detail ?? "Nothing needs you").ui(14, .regular, look).lineLimit(1)
            Text("Tap to open").ui(12, .medium, look).foregroundStyle(look.palette.mute)
        }
    }
}

/// Siri App Intent confirmation snippet ("Send to Analyst?"): shows target thread and dictated text.
public struct SendSnippetView: View {
    @Environment(\.look) private var look
    private let bird: PersonaBird
    private let personaName: String
    private let place: String
    private let text: String

    nonisolated public init(bird: PersonaBird, personaName: String, place: String, text: String) {
        self.bird = bird
        self.personaName = personaName
        self.place = place
        self.text = text
    }

    public var body: some View {
        let palette = look.palette
        VStack(alignment: .leading, spacing: 12) {
            Kicker(text: "cooee")
            Text("Send to \(personaName)?").ui(22, .bold, look)
            Text(place).ui(13, .regular, look).foregroundStyle(palette.mute)
            HStack(alignment: .top, spacing: 10) {
                BirdView(bird: bird, mood: .idle, size: 34)
                Text(text)
                    .ui(16, .regular, look)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.card, in: .rect(cornerRadius: 16))
            }
        }
        .padding(18)
        .foregroundStyle(palette.foreground)
        .surfaceLook()
    }
}

extension String {
    internal var lowercasedFirst: String { prefix(1).lowercased() + dropFirst() }
}
