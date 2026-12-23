// swift-tools-version: 6.2
// cooee's thin SwiftUI shell (Ardia): `@Observable` models over the Rust core in `CooeeFFI`; no Blocks, no TCA.
import PackageDescription

let strict: [SwiftSetting] = [.swiftLanguageMode(.v6)]

let package = Package(
    name: "Cooee",
    platforms: [.iOS(.v26), .macOS(.v26)],
    products: [.library(name: "CooeeUI", targets: ["CooeeUI"])],
    dependencies: [
        .package(path: "CooeeFFI"),
        .package(url: "https://github.com/argmaxinc/argmax-oss-swift", exact: "1.1.1"),
    ],
    targets: [
        .target(
            name: "CooeeUI",
            dependencies: [
                .product(name: "CooeeFFI", package: "CooeeFFI"),
                .product(name: "WhisperKit", package: "argmax-oss-swift"),
            ],
            resources: [.copy("Sprites"), .copy("Haptics"), .copy("Portraits")],
            swiftSettings: strict
        ),
        .testTarget(name: "CooeeUITests", dependencies: ["CooeeUI"], swiftSettings: strict),
    ]
)
