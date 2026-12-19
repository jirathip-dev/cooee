import CooeeCore

internal struct BirdColorway: Sendable, Equatable {
    internal let name: String
    internal let body: SIMD3<Float>
    internal let crest: SIMD3<Float>
    internal let beak: SIMD3<Float>
    internal let wing: SIMD3<Float>
    internal let yaw: Float
}

extension BirdLook {
    internal var colors: BirdColorway { Self.catalog[species]?[colorway] ?? Self.galah[0] }

    internal var label: String { "\(species.name), \(colors.name)" }

    private static let catalog: [BirdSpecies: [BirdColorway]] = [
        .galah: galah, .cockatoo: cockatoo, .budgie: budgie, .wren: wren, .kookaburra: kookaburra,
    ]

    private static let sides: [Float] = [-0.48, -0.26, 0.26, 0.48]

    private static func row(_ index: Int, _ name: String, _ paints: [SIMD3<Float>]) -> BirdColorway {
        BirdColorway(
            name: name, body: paints[0], crest: paints[1], beak: paints[2], wing: paints[3], yaw: sides[index])
    }

    private static let galah = [
        row(0, "Coral Pink", [[0.93, 0.47, 0.52], [0.98, 0.83, 0.85], [0.94, 0.89, 0.80], [0.64, 0.64, 0.68]]),
        row(1, "Peach Cream", [[0.97, 0.68, 0.52], [0.99, 0.92, 0.82], [0.94, 0.87, 0.74], [0.72, 0.66, 0.62]]),
        row(2, "Lavender Dusk", [[0.74, 0.62, 0.88], [0.95, 0.88, 0.96], [0.92, 0.87, 0.80], [0.52, 0.50, 0.62]]),
        row(
            3, "Eucalyptus Rose", [[0.60, 0.79, 0.68], [0.97, 0.82, 0.80], [0.94, 0.89, 0.79], [0.46, 0.58, 0.54]]),
    ]

    private static let cockatoo = [
        row(0, "Butter Cream", [[0.95, 0.89, 0.66], [0.98, 0.62, 0.18], [0.26, 0.27, 0.27], [0.90, 0.82, 0.56]]),
        row(1, "Snow Sulphur", [[0.97, 0.96, 0.92], [0.99, 0.82, 0.18], [0.24, 0.24, 0.26], [0.90, 0.90, 0.86]]),
        row(2, "Major Mitchell", [[0.98, 0.80, 0.76], [0.95, 0.36, 0.30], [0.82, 0.76, 0.68], [0.97, 0.92, 0.90]]),
        row(
            3, "Red-Tailed Black", [[0.22, 0.21, 0.23], [0.92, 0.30, 0.22], [0.56, 0.52, 0.48], [0.17, 0.16, 0.18]]),
    ]

    private static let budgie = [
        row(0, "Eucalyptus", [[0.50, 0.80, 0.44], [0.98, 0.88, 0.38], [0.86, 0.66, 0.38], [0.86, 0.86, 0.46]]),
        row(1, "Sky Blue", [[0.48, 0.76, 0.94], [0.97, 0.96, 0.90], [0.86, 0.70, 0.42], [0.82, 0.88, 0.94]]),
        row(2, "Lemon Sun", [[0.97, 0.88, 0.40], [0.99, 0.95, 0.70], [0.88, 0.58, 0.30], [0.92, 0.86, 0.52]]),
        row(3, "Violet Mist", [[0.70, 0.64, 0.92], [0.97, 0.94, 0.84], [0.84, 0.68, 0.40], [0.84, 0.82, 0.92]]),
    ]

    private static let wren = [
        row(0, "Superb Cobalt", [[0.55, 0.74, 0.92], [0.20, 0.42, 0.88], [0.20, 0.20, 0.24], [0.52, 0.42, 0.34]]),
        row(1, "Teal Lagoon", [[0.50, 0.80, 0.78], [0.10, 0.44, 0.52], [0.22, 0.24, 0.26], [0.48, 0.42, 0.36]]),
        row(2, "Red-Backed", [[0.26, 0.25, 0.29], [0.90, 0.30, 0.22], [0.20, 0.20, 0.22], [0.40, 0.32, 0.28]]),
        row(3, "Splendid Lilac", [[0.66, 0.70, 0.96], [0.36, 0.28, 0.80], [0.26, 0.26, 0.30], [0.48, 0.44, 0.58]]),
    ]

    private static let kookaburra = [
        row(0, "Oat Russet", [[0.95, 0.91, 0.82], [0.42, 0.28, 0.20], [0.26, 0.22, 0.20], [0.56, 0.40, 0.28]]),
        row(1, "Honey Gold", [[0.98, 0.76, 0.34], [0.52, 0.28, 0.12], [0.30, 0.24, 0.20], [0.72, 0.42, 0.18]]),
        row(2, "Blue-Winged", [[0.70, 0.84, 0.95], [0.30, 0.36, 0.52], [0.28, 0.24, 0.22], [0.22, 0.44, 0.80]]),
        row(3, "Mocha Cream", [[0.62, 0.46, 0.36], [0.96, 0.89, 0.78], [0.22, 0.18, 0.16], [0.38, 0.26, 0.20]]),
    ]
}
