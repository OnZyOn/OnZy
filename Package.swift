// swift-tools-version:6.0
import PackageDescription

let v5: [SwiftSetting] = [.swiftLanguageMode(.v5)]
let package = Package(
    name: "OnZy",
    platforms: [.macOS("26.0")],
    targets: [
        .target(name: "OnZyCore", swiftSettings: v5),
        .target(name: "OnZyBrowser", dependencies: ["OnZyCore"], swiftSettings: v5),
        .executableTarget(name: "OnZy", dependencies: ["OnZyCore", "OnZyBrowser"], swiftSettings: v5),
        .executableTarget(name: "onzy-cli", dependencies: ["OnZyCore"], swiftSettings: v5),
        .testTarget(name: "OnZyCoreTests", dependencies: ["OnZyCore"], swiftSettings: v5),
        .testTarget(name: "OnZyBrowserTests", dependencies: ["OnZyCore", "OnZyBrowser", "OnZy"], swiftSettings: v5),
    ]
)
