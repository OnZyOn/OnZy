import AppKit
import Foundation
import Testing
@testable import OnZy
@testable import OnZyCore

/// Uses its own clipboard and folder; the person's are left alone.
@MainActor @Suite(.serialized) struct PasteTests {
    let board = NSPasteboard.withUniqueName()
    let model: AppModel
    let png: Data
    init() {
        _ = NSApplication.shared
        model = AppModel(store: Store(root: FileManager.default.temporaryDirectory.appendingPathComponent("onzy-paste-\(UUID().uuidString)")), board: board)
        let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 40, pixelsHigh: 30, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        png = rep.representation(using: .png, properties: [:])!
    }
    /// Returns true when the key went on to the text field.
    @discardableResult func press(_ modifier: NSEvent.ModifierFlags) -> Bool {
        let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifier, timestamp: 0, windowNumber: 0, context: nil, characters: "v", charactersIgnoringModifiers: "v", isARepeat: false, keyCode: 9)!
        return !model.takesKey(key)
    }

    @Test func pictureIsPastedWithTheKeyboard() {
        board.clearContents(); board.setData(png, forType: .png)
        #expect(!press(.command) && model.photos.count == 1)
        #expect(!press(.control) && model.photos.count == 2)
        #expect(press([.command, .shift]) && model.photos.count == 2)
    }
    @Test func fileFromFinderIsPasted() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("onzy-\(UUID().uuidString).png")
        try png.write(to: file); defer { try? FileManager.default.removeItem(at: file) }
        board.clearContents(); board.writeObjects([file as NSURL])
        #expect(!press(.command) && model.photos.count == 1)
    }
    @Test func textStaysText() {
        board.clearContents(); board.setString("ahoj", forType: .string)
        #expect(press(.command) && model.photos.isEmpty)
        // A spreadsheet copies cells as text and as a picture.
        board.setData(png, forType: .png)
        #expect(press(.command) && model.photos.isEmpty)
    }
}
