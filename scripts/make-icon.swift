// Draws the OnZy logo and writes Resources/OnZy.icns and Resources/OnZy-logo.png.
// Run from the project folder: swift scripts/make-icon.swift [version], e.g. 0.2 for a small number under the name.
import AppKit

let clay = NSColor(srgbRed: 0.88, green: 0.49, blue: 0.34, alpha: 1)
let teal = NSColor(srgbRed: 0.20, green: 0.68, blue: 0.61, alpha: 1)
let paper = NSColor(srgbRed: 0.96, green: 0.96, blue: 0.93, alpha: 1)

/// Closed wave around a circle: the radius swells `waves` times per turn.
func wavyCircle(center: CGPoint, radius: CGFloat, depth: CGFloat, waves: CGFloat) -> NSBezierPath {
    let path = NSBezierPath()
    for i in 0..<1440 {
        let t = CGFloat(i) / 1440 * 2 * .pi
        let r = radius + depth * cos(waves * t)
        let p = CGPoint(x: center.x + r * cos(t), y: center.y + r * sin(t))
        if i == 0 { path.move(to: p) } else { path.line(to: p) }
    }
    path.close(); path.lineJoinStyle = .round
    return path
}

func png(_ pixels: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4,
                               hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let scale = NSAffineTransform(); scale.scale(by: CGFloat(pixels) / 1024); scale.concat()

    // macOS icon grid: an 824 pt tile on a 1024 pt canvas.
    let tile = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 185, yRadius: 185)
    NSGradient(starting: NSColor(srgbRed: 0.20, green: 0.20, blue: 0.18, alpha: 1), ending: NSColor(srgbRed: 0.10, green: 0.10, blue: 0.09, alpha: 1))!.draw(in: tile, angle: -90)

    let center = CGPoint(x: 512, y: 512)
    let ring = wavyCircle(center: center, radius: 322, depth: 20, waves: 14)
    ring.lineWidth = 40
    // One ring, two halves: Claude and ChatGPT, split on a slant.
    for (color, side) in [(clay, CGFloat(-1)), (teal, 1)] {
        NSGraphicsContext.saveGraphicsState()
        let half = NSBezierPath(rect: NSRect(x: side < 0 ? -1024 : 0, y: -1024, width: 1024, height: 2048))
        let turn = NSAffineTransform(); turn.translateX(by: center.x, yBy: center.y); turn.rotate(byDegrees: -25)
        half.transform(using: turn as AffineTransform)
        half.addClip(); color.setStroke(); ring.stroke()
        NSGraphicsContext.restoreGraphicsState()
    }

    let base = NSFont.systemFont(ofSize: 190, weight: .heavy)
    let font = NSFont(descriptor: base.fontDescriptor.withDesign(.rounded)!, size: 190)!
    let name = NSAttributedString(string: "OnZy", attributes: [.font: font, .foregroundColor: paper, .kern: -4])
    // Centre on the capital letters; the tail of the y hangs below.
    name.draw(at: CGPoint(x: center.x - name.size().width / 2 - 2, y: center.y - font.capHeight / 2 + 14 + font.descender))
    if CommandLine.arguments.count > 1 {
        let small = NSFont(descriptor: base.fontDescriptor.withDesign(.rounded)!, size: 96)!
        let version = NSAttributedString(string: CommandLine.arguments[1], attributes: [.font: small, .foregroundColor: paper.withAlphaComponent(0.75)])
        version.draw(at: CGPoint(x: center.x - version.size().width / 2, y: center.y - 215))
    }
    NSGraphicsContext.current = nil
    return rep.representation(using: .png, properties: [:])!
}

let set = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("OnZy-\(UUID().uuidString).iconset")
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    try png(size).write(to: set.appendingPathComponent("icon_\(size)x\(size).png"))
    try png(size * 2).write(to: set.appendingPathComponent("icon_\(size)x\(size)@2x.png"))
}
try png(1024).write(to: URL(fileURLWithPath: "Resources/OnZy-logo.png"))
let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", set.path, "-o", "Resources/OnZy.icns"]
try tool.run(); tool.waitUntilExit()
try FileManager.default.removeItem(at: set)
print(tool.terminationStatus == 0 ? "Hotovo: Resources/OnZy.icns" : "iconutil selhal")
