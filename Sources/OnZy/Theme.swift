import AppKit
import SwiftUI

/// Quiet neutral surfaces; the only colours with meaning are the two providers.
enum Theme {
    static let canvas = dynamic(0xFFFFFF, 0x22221F)
    static let side = dynamic(0xF5F5F2, 0x1A1A18)
    static let raised = dynamic(0xF0F0EC, 0x2F2F2B)
    static let line = dynamic(0xE0E0DA, 0x3B3B36)
    /// Send button: ink on paper, paper on ink.
    static let ink = dynamic(0x1F1F1C, 0xF1F1EC)
    static let onInk = dynamic(0xFFFFFF, 0x1A1A18)
    static let column: CGFloat = 720

    private static func dynamic(_ light: Int, _ dark: Int) -> Color {
        Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? rgb(dark) : rgb(light) })
    }
    private static func rgb(_ v: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(v >> 16 & 255) / 255, green: CGFloat(v >> 8 & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1)
    }
}
