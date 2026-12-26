// The rows, buttons and captions every connector screen is made of (`docs/design`, "Connectors").
import CooeeFFI
import SwiftUI

/// Rows on one card, with a line between them.
struct ConnectorCard<Item, Row: View>: View {
    @Environment(\.look) private var look
    let items: [Item]
    @ViewBuilder let row: (Item) -> Row

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                if index > 0 { Rectangle().fill(look.palette.edge).frame(height: 1) }
                row(item)
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
    }
}

/// A name, what to say about it, and what the owner can do at its end. Tapping the words opens it.
struct ConnectorRow<Act: View>: View {
    @Environment(\.look) private var look
    var plug = true
    /// The size the bot panel's other cards use.
    var small = false
    let title: String
    var about = ""
    var problem: String?
    var open: (() -> Void)?
    @ViewBuilder let act: () -> Act

    var body: some View {
        HStack(spacing: 11) {
            if let open {
                Button(action: open) { words }.buttonStyle(.plain)
            } else {
                words
            }
            act()
        }
        .padding(.horizontal, 13).padding(.vertical, 10)
        .frame(minHeight: plug || !about.isEmpty ? 60 : 50)
    }

    private var words: some View {
        HStack(spacing: 11) {
            if plug {
                Image(systemName: "powerplug.portrait").font(.system(size: 17, weight: .regular))
                    .foregroundStyle(look.palette.foreground).frame(width: 18)
            }
            VStack(alignment: .leading, spacing: 1) {
                Text(title).ui(small ? 15 : 16, .medium, look).foregroundStyle(look.palette.foreground).lineLimit(1)
                if !about.isEmpty {
                    Text(about).ui(small ? 12 : 14, .regular, look).foregroundStyle(look.palette.mute).lineLimit(2)
                }
                if let problem { ConnectorProblem(text: problem) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .contentShape(.rect)
    }
}

/// Why something the owner did here failed.
struct ConnectorProblem: View {
    @Environment(\.look) private var look
    let text: String

    var body: some View {
        Text(text).ui(14, .regular, look).foregroundStyle(look.palette.red)
            .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
    }
}

struct ConnectorCaption: View {
    @Environment(\.look) private var look
    let text: String

    var body: some View {
        Text(text).ui(14, .medium, look).foregroundStyle(look.palette.mute)
            .padding(.horizontal, 4).padding(.top, 14).padding(.bottom, 6)
    }
}

struct ConnectorChevron: View {
    @Environment(\.look) private var look

    var body: some View {
        Image(systemName: "chevron.right").font(.system(size: 14, weight: .medium))
            .foregroundStyle(look.palette.mute).accessibilityHidden(true)
    }
}

/// The small button at the end of a row.
struct ConnectorButton: View {
    @Environment(\.look) private var look
    let label: String
    var of = ""
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(label).ui(14, .semibold, look).lineLimit(1).fixedSize()
                .foregroundStyle(look.palette.foreground)
                .padding(.horizontal, 13).frame(minHeight: 30)
                .background(look.palette.raised, in: .capsule)
                .padding(.vertical, 7).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .padding(.vertical, -7)
        .accessibilityLabel(of.isEmpty ? label : "\(label), \(of)")
    }
}

struct ConnectorSwitch: View {
    @Environment(\.look) private var look
    let label: String
    let on: Bool
    let change: (Bool) -> Void

    var body: some View {
        Toggle(label, isOn: Binding(get: { on }, set: change))
            .labelsHidden().toggleStyle(.switch).tint(look.palette.green)
    }
}

/// The page a connector sheet shows: its header, then what scrolls.
struct ConnectorPage<Content: View>: View {
    let title: String
    let back: () -> Void
    var add: (() -> Void)?
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            SheetHeader(title: title, back: back, add: add, addLabel: "Add a connector")
            StillScroll {
                VStack(alignment: .leading, spacing: 0) { content() }
                    .padding(.horizontal, 17).padding(.top, 12).padding(.bottom, 24)
                    .frame(maxWidth: 640, alignment: .leading).frame(maxWidth: .infinity)
            }
        }
        .background(Backdrop())
    }
}
