// Package the supplied PNG without redrawing or overwriting the artwork.
// Run from the project directory with swift scripts/make-icon.swift.
import Foundation

func run(_ executable: String, _ arguments: [String]) throws {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: executable)
    process.arguments = arguments
    try process.run()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else {
        throw NSError(domain: executable, code: Int(process.terminationStatus))
    }
}

let fm = FileManager.default
let source = URL(fileURLWithPath: "Resources/OnZy-logo.png")
let set = fm.temporaryDirectory.appendingPathComponent("OnZy-\(UUID()).iconset")
try fm.createDirectory(at: set, withIntermediateDirectories: false)
defer { try? fm.removeItem(at: set) }
for size in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let suffix = scale == 1 ? "" : "@2x"
        let target = set.appendingPathComponent("icon_\(size)x\(size)\(suffix).png")
        let pixels = size * scale
        if pixels == 1024 {
            try fm.copyItem(at: source, to: target)
        } else {
            try run("/usr/bin/sips", ["-Z", String(pixels), source.path, "--out", target.path])
        }
    }
}
try run("/usr/bin/iconutil", ["-c", "icns", set.path, "-o", "Resources/OnZy.icns"])
