// swift-tools-version: 6.2
// cooee's Rust core for Swift: the XCFramework and bindings `scripts/build-apple-ffi.sh` generates.
import PackageDescription

let package = Package(
    name: "CooeeFFI",
    platforms: [.iOS(.v26), .macOS(.v26)],
    products: [.library(name: "CooeeFFI", targets: ["CooeeFFI"])],
    targets: [
        .binaryTarget(name: "CooeeFFIRust", path: "CooeeFFIRust.xcframework"),
        .target(
            name: "CooeeFFI",
            dependencies: ["CooeeFFIRust"],
            swiftSettings: [.swiftLanguageMode(.v6)],
            linkerSettings: [
                .linkedFramework("CoreFoundation"),
                .linkedFramework("Foundation"),
                .linkedFramework("Metal"),
                .linkedFramework("QuartzCore"),
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
            ]
        ),
        .testTarget(name: "CooeeFFITests", dependencies: ["CooeeFFI"], swiftSettings: [.swiftLanguageMode(.v6)]),
    ]
)
