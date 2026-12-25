// What a routine runs on: its schedule, or what it waits for.
import CooeeFFI
import SwiftUI

struct RoutineKinds: View {
    @Environment(\.look) private var look
    @Binding var waits: Bool

    var body: some View {
        HStack(spacing: 0) {
            kind("On a schedule", false)
            kind("When something happens", true)
        }
        .padding(2)
        .background(look.palette.raised, in: .rect(cornerRadius: 10))
        .animation(.snappy(duration: 0.2), value: waits)
    }

    private func kind(_ label: String, _ value: Bool) -> some View {
        let on = waits == value
        return Button { waits = value } label: {
            Text(label).ui(13, .medium, look).lineLimit(1)
                .foregroundStyle(on ? look.palette.foreground : look.palette.mute)
                .padding(.horizontal, 12).padding(.vertical, 6)
                .background {
                    if on {
                        RoundedRectangle(cornerRadius: 8).fill(look.palette.background)
                            .shadow(color: .black.opacity(0.15), radius: 1.5, y: 1)
                    }
                }
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

struct ScheduleFields: View {
    @Environment(\.look) private var look
    @Bindable var routine: RoutineEditor

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack(alignment: .top, spacing: 10) {
                Pick(repeatLabel(repeat: routine.draft.repeat), of: routine.repeats, label: repeatLabel(repeat:)) {
                    routine.draft.repeat = $0
                }
                .faulty(routine.fault(.repeat))
                if routine.draft.repeat == .custom {
                    StillField(placeholder: "0 9 * * *", text: $routine.draft.cron).fieldCard(look)
                }
                if routine.draft.repeat == .once {
                    Moment(text: $routine.draft.date, format: "yyyy-MM-dd", parts: .date, name: "Date")
                        .faulty(routine.fault(.date))
                }
                if routine.draft.repeat != .custom {
                    Moment(text: $routine.draft.time, format: "H:mm", parts: .hourAndMinute, name: "Time")
                        .faulty(routine.fault(.time))
                }
            }
            if routine.draft.repeat == .weekly {
                Chips(all: [Weekday.mon, .tue, .wed, .thu, .fri, .sat, .sun], label: weekdayLabel(day:)) {
                    routine.draft.days.contains($0)
                } tap: { routine.toggle($0) }
                .faulty(routine.fault(.days))
            }
            if routine.draft.repeat == .everyFewHours {
                Chips(all: Array(routineHours()), label: { "\($0) h" }) { routine.draft.hours == $0 } tap: {
                    routine.draft.hours = $0
                }
            }
        }
    }
}

struct EventFields: View {
    @Environment(\.look) private var look
    @Bindable var routine: RoutineEditor

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            if let event = routine.event {
                Pick(happeningLabel(event: event), of: routine.events, label: happeningLabel(event:)) {
                    routine.event = $0
                }
                .faulty(routine.fault(.event))
                if event == .github {
                    plain("owner/name", $routine.draft.repo).faulty(routine.fault(.repo))
                    plain("pull_request.opened, push", $routine.draft.events).faulty(routine.fault(.events))
                }
                if let address = routine.address { webhook(address) }
            } else {
                Text("Nothing outside can reach this Mac yet. Set up [hooks] in its config.")
                    .ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
        }
    }

    private func plain(_ hint: String, _ text: Binding<String>) -> some View {
        StillField(placeholder: hint, text: text)
            .autocorrectionDisabled()
            #if os(iOS)
                .textInputAutocapitalization(.never)
            #endif
            .fieldCard(look)
    }

    private func webhook(_ address: String) -> some View {
        VStack(spacing: 0) {
            row("Address", address) { SmallButton("Copy") { copy(address) } }
            Edge()
            switch routine.key {
            case .shown(let key): row("Key", key) { SmallButton("Copy") { copy(key) } }
            case .failed(let why): row("Key", why) { show }
            case .hidden, .asked: row("Key", String(repeating: "•", count: 13)) { show }
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
    }

    private var show: some View {
        SmallButton("Show") { Task { await routine.showKey() } }.disabled(routine.key == .asked)
    }

    private func row(_ title: String, _ about: String, @ViewBuilder end: () -> some View) -> some View {
        HStack(spacing: 11) {
            VStack(alignment: .leading, spacing: 1) {
                Text(title).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                Text(about).ui(13, .regular, look).foregroundStyle(look.palette.mute)
                    .lineLimit(1).truncationMode(.middle)
            }
            Spacer(minLength: 0)
            end()
        }
        .padding(.horizontal, 13).padding(.vertical, 10)
    }

    private func copy(_ text: String) {
        #if os(iOS)
            UIPasteboard.general.string = text
        #else
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
        #endif
    }
}
