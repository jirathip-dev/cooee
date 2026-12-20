// Bird species & colorway picker for Persona Edit (`bird-<species>-<colorway>`).
import CooeeFFI
import SwiftUI

internal struct BirdPickerView: View {
    @Environment(\.look) private var look
    @Binding var bird: PersonaBird
    @Binding var avatar: String?
    let lockToGalah: Bool

    private static let speciesList: [BirdSpecies] = [
        .galah, .cockatoo, .budgie, .wren, .kookaburra, .magpie, .rosella, .lorikeet,
    ]
    private static let colorways: [UInt8] = [0, 1, 2, 3]

    var body: some View {
        VStack(spacing: 14) {
            BirdView(bird: bird, mood: .idle, size: 96)
            if !lockToGalah {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 78), spacing: 8)], spacing: 8) {
                    ForEach(Self.speciesList, id: \.self) { species in
                        speciesCell(species)
                    }
                }
            }
            HStack(spacing: 10) {
                Text("Colourway").ui(13, .medium, look).foregroundStyle(look.palette.mute)
                Spacer()
                ForEach(Self.colorways, id: \.self) { cw in
                    Button { select(species: bird.species, colorway: cw) } label: {
                        Text("\(cw + 1)")
                            .ui(13, .semibold, look)
                            .foregroundStyle(bird.colorway == cw ? .white : look.palette.foreground)
                            .frame(width: 30, height: 30)
                            .background(
                                bird.colorway == cw ? look.palette.lead : look.cardFill,
                                in: Circle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(14)
    }

    private func speciesCell(_ species: BirdSpecies) -> some View {
        let active = bird.species == species
        return Button { select(species: species, colorway: bird.colorway) } label: {
            VStack(spacing: 4) {
                Circle()
                    .fill(species.plumage.gradient)
                    .frame(width: 24, height: 24)
                    .overlay {
                        if active { Circle().strokeBorder(look.palette.lead, lineWidth: 2) }
                    }
                Text(species.name).ui(11, active ? .semibold : .regular, look)
                    .foregroundStyle(active ? look.palette.foreground : look.palette.mute)
                    .lineLimit(1)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 6)
            .background(active ? look.palette.lead.opacity(0.14) : .clear, in: RoundedRectangle(cornerRadius: look.radius(10)))
        }
        .buttonStyle(.plain)
    }

    private func select(species: BirdSpecies, colorway: UInt8) {
        let finalSpecies: BirdSpecies = lockToGalah ? .galah : species
        bird = PersonaBird(species: finalSpecies, colorway: colorway)
        avatar = "bird-\(finalSpecies)-\(colorway)"
    }
}
