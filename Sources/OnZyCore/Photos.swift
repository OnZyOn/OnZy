import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers
import Vision

public enum Photos {
    public static let most = 6
    /// Enough to read a page of text.
    static let keptSide = 2400
    /// What a model gets to see. Its price grows with the area, and the text has been read before.
    static let sentSide = 768

    /// Redraws the picture as a smaller JPEG. Location and other camera data are left behind.
    static func shrink(_ source: CGImageSource, to side: Int, quality: Double) -> Data? {
        let options = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                       kCGImageSourceThumbnailMaxPixelSize: side] as CFDictionary
        let out = NSMutableData()
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options),
              let target = CGImageDestinationCreateWithData(out, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(target, image, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
        return CGImageDestinationFinalize(target) ? out as Data : nil
    }

    /// Runs `work` with small copies, which are deleted afterwards.
    static func withSmallCopies<T>(_ photos: [URL], _ work: ([URL]) async throws -> T) async throws -> T {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("onzy-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let copies = try photos.enumerated().map { i, photo in
            guard let source = CGImageSourceCreateWithURL(photo as CFURL, nil), let data = shrink(source, to: sentSide, quality: 0.75) else {
                throw ProviderError("Fotku \(i + 1) se nepodařilo otevřít.")
            }
            let copy = folder.appendingPathComponent("fotka-\(i + 1).jpg")
            try data.write(to: copy)
            return copy
        }
        return try await work(copies)
    }

    /// Everything macOS finds by itself, free of charge: text, codes and what is in the picture.
    public static func read(_ photo: URL) async -> String {
        var ocr = RecognizeTextRequest()
        ocr.recognitionLevel = .accurate; ocr.usesLanguageCorrection = true
        ocr.recognitionLanguages = [Locale.Language(identifier: "cs-CZ"), Locale.Language(identifier: "en-US")]
        ocr.automaticallyDetectsLanguage = true
        let request = ocr
        async let lines = try? request.perform(on: photo).compactMap { $0.topCandidates(1).first?.string }
        async let codes = try? DetectBarcodesRequest().perform(on: photo).compactMap(\.payloadString)
        async let labels = try? ClassifyImageRequest().perform(on: photo).filter { $0.confidence >= 0.3 }.sorted { $0.confidence > $1.confidence }.prefix(8)
        async let faces = try? DetectFaceRectanglesRequest().perform(on: photo).count
        var found: [String] = []
        if let labels = await labels, !labels.isEmpty {
            found.append("Na fotce je pravděpodobně: " + labels.map { "\($0.identifier.replacingOccurrences(of: "_", with: " ")) (\(Int($0.confidence * 100)) %)" }.joined(separator: ", "))
        }
        if let faces = await faces, faces > 0 { found.append("Počet obličejů: \(faces)") }
        if let codes = await codes, !codes.isEmpty { found.append("Kódy: " + codes.joined(separator: ", ")) }
        if let lines = await lines, !lines.isEmpty { found.append("Text na fotce:\n" + lines.joined(separator: "\n").prefix(8000)) }
        return found.isEmpty ? "Mac na fotce nic nerozpoznal." : found.joined(separator: "\n")
    }
}

extension Store {
    private var photoFolder: URL { root.appendingPathComponent("photos") }
    /// Keeps OnZy's own copy, so the conversation survives when the original is moved.
    public func addPhoto(_ data: Data) throws -> URL {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil), let jpeg = Photos.shrink(source, to: Photos.keptSide, quality: 0.85) else {
            throw ProviderError("Tenhle obrázek se nepodařilo otevřít.")
        }
        try FileManager.default.createDirectory(at: photoFolder, withIntermediateDirectories: true)
        let file = photoFolder.appendingPathComponent("\(UUID().uuidString).jpg")
        try jpeg.write(to: file)
        return file
    }
    /// Removes copies no conversation uses, such as photos that were added but never sent.
    public func dropPhotos(except runs: [Run]) {
        let used = Set(runs.flatMap { $0.photos ?? [] }.map(\.lastPathComponent))
        for file in (try? FileManager.default.contentsOfDirectory(at: photoFolder, includingPropertiesForKeys: nil)) ?? []
        where file.pathExtension == "jpg" && !used.contains(file.lastPathComponent) { try? FileManager.default.removeItem(at: file) }
    }
}
