// swift-tools-version: 6.2
// cooee's thin SwiftUI shell (Ardia): `@Observable` models over the Rust core in `CooeeFFI`; no Blocks, no TCA.
import PackageDescription

let strict: [SwiftSetting] = [.swiftLanguageMode(.v6)]

let package = Package(
    name: "Cooee",
    platforms: [.iOS(.v26), .macOS(.v26)],
    products: [.library(name: "CooeeUI", targets: ["CooeeUI"])],
    dependencies: [.package(path: "CooeeFFI")],
    targets: [
        .target(
            name: "CooeeUI",
            dependencies: [.product(name: "CooeeFFI", package: "CooeeFFI")],
            resources: [.copy("Sprites")],
            swiftSettings: strict
        ),
        .testTarget(name: "CooeeUITests", dependencies: ["CooeeUI"], swiftSettings: strict),
    ]
)
