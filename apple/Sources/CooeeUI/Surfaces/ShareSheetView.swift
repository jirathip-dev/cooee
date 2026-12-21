// Thin native SwiftUI Share Sheet (`ShareSheetView`) for the iOS Share Extension (zero Blocks, zero TCA).
import CooeeFFI
import SwiftUI

public struct ShareSheetView: View {
    @Environment(\.colorScheme) private var scheme
    @Bindable private var model: ShareModel

    public init(model: ShareModel) {
        self.model = model
    }

    private var look: Look { Look(palette: .cooee(scheme), mode: .modern, still: true) }

    public var body: some View {
        NavigationStack {
            Group {
                if !model.loaded {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if !model.isPaired {
                    unpairedView
                } else if let picked = model.picked {
                    confirmView(persona: picked)
                } else {
                    pickerView
                }
            }
            .background(Backdrop())
            .environment(\.look, look)
            .tint(look.palette.lead)
        }
        .task { model.load() }
    }

    private var unpairedView: some View {
        VStack(spacing: 14) {
            BirdView(bird: PersonaBird(species: .galah, colorway: 0), mood: .idle, size: 68)
            Text("Open cooee and pair a server first")
                .ui(16, .medium, look)
                .foregroundStyle(look.palette.foreground)
                .multilineTextAlignment(.center)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .navigationTitle("Send to a persona")
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel") { model.cancel() }
            }
        }
    }

    private var pickerView: some View {
        let palette = look.palette
        return ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                sharingCard
                VStack(alignment: .leading, spacing: 8) {
                    Kicker(text: "To")
                    VStack(spacing: 0) {
                        ForEach(Array(model.recipients.enumerated()), id: \.element.id) { idx, persona in
                            if idx > 0 { Hairline() }
                            recipientRow(persona)
                        }
                    }
                    .background(palette.card, in: RoundedRectangle(cornerRadius: 14))
                    if let cache = model.cache {
                        let clock = GlanceCache(glance: cache.glance, personas: cache.personas, threads: cache.threads, host: "").asOf()
                        Text("Each goes to that persona's latest chat, or starts a new one. A\(clock.dropFirst()).")
                            .ui(12, .regular, look)
                            .foregroundStyle(palette.mute)
                            .padding(.horizontal, 4)
                    }
                }
            }
            .padding(16)
        }
        .navigationTitle("Send to a persona")
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel") { model.cancel() }
            }
        }
    }

    private func recipientRow(_ persona: CachedPersona) -> some View {
        let place = model.destination(for: persona)
        let palette = look.palette
        return Button { model.pick(persona) } label: {
            HStack(spacing: 10) {
                BirdView(bird: persona.bird.personaBird, mood: .idle, size: 32)
                VStack(alignment: .leading, spacing: 2) {
                    Text(persona.name).ui(15, .semibold, look).foregroundStyle(palette.foreground)
                    Text(place?.title ?? "A new chat").ui(13, .regular, look).foregroundStyle(palette.mute).lineLimit(1)
                }
                Spacer(minLength: 6)
                if let place {
                    Text(Since.wait(place.since, model.now)).ui(12, .regular, look).foregroundStyle(palette.mute)
                }
                Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(palette.mute)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }

    private func confirmView(persona: CachedPersona) -> some View {
        let palette = look.palette
        let place = model.destination(for: persona)
        return ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                sharingCard
                VStack(alignment: .leading, spacing: 8) {
                    Kicker(text: "Goes to")
                    HStack(spacing: 10) {
                        BirdView(bird: persona.bird.personaBird, mood: .idle, size: 32)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(place?.title ?? "A new chat").ui(15, .semibold, look).foregroundStyle(palette.foreground)
                            if place != nil {
                                Text("The latest chat").ui(12, .regular, look).foregroundStyle(palette.mute)
                            }
                        }
                        Spacer()
                    }
                    .padding(14)
                    .background(palette.card, in: RoundedRectangle(cornerRadius: 14))
                }
                VStack(alignment: .leading, spacing: 8) {
                    Kicker(text: "Add a line")
                    TextField("Optional", text: $model.note, axis: .vertical)
                        .textFieldStyle(.plain)
                        .ui(15, .regular, look)
                        .lineLimit(1...4)
                        .padding(12)
                        .background(palette.card, in: RoundedRectangle(cornerRadius: 14))
                }
                if model.deliveryFailed {
                    Text("Delivery unconfirmed. Check the chat before sending again.")
                        .ui(13, .medium, look)
                        .foregroundStyle(palette.red)
                }
            }
            .padding(16)
        }
        .navigationTitle("Send to \(persona.name)?")
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button(model.sending ? "Cancel" : "Back") {
                    if model.sending { model.cancel() } else { model.back() }
                }
            }
            ToolbarItem(placement: .confirmationAction) {
                if model.sending {
                    ProgressView()
                } else {
                    Button("Send") { Task { await model.send() } }.fontWeight(.semibold)
                }
            }
        }
    }

    private var sharingCard: some View {
        let palette = look.palette
        return VStack(alignment: .leading, spacing: 8) {
            Kicker(text: "Sharing")
            HStack(spacing: 12) {
                Image(systemName: itemIcon)
                    .font(.system(size: 18, weight: .semibold))
                    .foregroundStyle(palette.lead)
                    .frame(width: 36, height: 36)
                    .background(palette.lead.opacity(0.14), in: RoundedRectangle(cornerRadius: 10))
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.item.title).ui(14, .semibold, look).foregroundStyle(palette.foreground).lineLimit(2)
                    Text(model.item.detail).ui(12, .regular, look).foregroundStyle(palette.mute)
                }
                Spacer(minLength: 0)
            }
            .padding(14)
            .background(palette.card, in: RoundedRectangle(cornerRadius: 14))
        }
    }

    private var itemIcon: String {
        switch model.item {
        case .link: "link"
        case .file(_, _, photo: true): "photo"
        case .file(_, _, photo: false): "doc"
        }
    }
}
