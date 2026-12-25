// The small controls of the routine sheet's fields.
import SwiftUI

/// A value picked from a short menu.
struct Pick<Value: Hashable>: View {
    @Environment(\.look) private var look
    let shown: String
    let all: [Value]
    let label: (Value) -> String
    let pick: (Value) -> Void

    init(_ shown: String, of all: [Value], label: @escaping (Value) -> String, pick: @escaping (Value) -> Void) {
        self.shown = shown
        self.all = all
        self.label = label
        self.pick = pick
    }

    var body: some View {
        if look.still {
            face
        } else {
            Menu {
                ForEach(all, id: \.self) { value in Button(label(value)) { pick(value) } }
            } label: { face }
        }
    }

    private var face: some View {
        HStack(spacing: 5) {
            Text(shown).ui(15, .regular, look).lineLimit(1)
            Image(systemName: "chevron.down").font(.system(size: 10, weight: .semibold))
            Spacer(minLength: 0)
        }
        .foregroundStyle(look.palette.foreground)
        .fieldCard(look)
        .contentShape(.rect)
    }
}

/// A date or a time as the server writes it, turned on a wheel.
struct Moment: View {
    @Environment(\.look) private var look
    @Binding var text: String
    let format: String
    let parts: DatePickerComponents
    let name: String
    @State private var turning = false

    private var clock: DateFormatter {
        let clock = DateFormatter()
        clock.locale = Locale(identifier: "en_US_POSIX")
        clock.dateFormat = format
        return clock
    }

    private var value: Binding<Date> {
        Binding(get: { clock.date(from: text) ?? .now }, set: { text = clock.string(from: $0) })
    }

    var body: some View {
        Button { turning = true } label: {
            Text(text).ui(15, .regular, look).foregroundStyle(look.palette.foreground).lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                .fieldCard(look)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name).accessibilityValue(text)
        .popover(isPresented: $turning) {
            DatePicker(name, selection: value, displayedComponents: parts)
                .labelsHidden()
                #if os(iOS)
                    .datePickerStyle(.wheel)
                #endif
                .environment(\.locale, Locale(identifier: "en_GB"))
                .padding(.horizontal, 12)
                .presentationCompactAdaptation(.popover)
        }
    }
}

/// A row of short choices, each on or off.
struct Chips<Value: Hashable>: View {
    @Environment(\.look) private var look
    let all: [Value]
    let label: (Value) -> String
    let on: (Value) -> Bool
    let tap: (Value) -> Void

    var body: some View {
        HStack(spacing: 5) {
            ForEach(all, id: \.self) { value in
                let on = on(value)
                Button { tap(value) } label: {
                    Text(label(value)).ui(13, .medium, look).lineLimit(1)
                        .foregroundStyle(on ? look.palette.background : look.palette.foreground)
                        .frame(maxWidth: .infinity, minHeight: 36)
                        .background(on ? look.palette.foreground : look.palette.card, in: .rect(cornerRadius: 10))
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
    }
}

struct SmallButton: View {
    @Environment(\.look) private var look
    let label: String
    let action: () -> Void

    init(_ label: String, action: @escaping () -> Void) {
        self.label = label
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            Text(label).ui(13, .semibold, look).foregroundStyle(look.palette.foreground)
                .padding(.horizontal, 13).frame(minHeight: 30)
                .background(look.palette.raised, in: .capsule)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

extension View {
    /// The field, with why its value is wrong under it.
    func faulty(_ why: String?) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            self
            Fault(why)
        }
    }
}
