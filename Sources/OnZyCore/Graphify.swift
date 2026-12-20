import CryptoKit
import Foundation

/// A map of the code in a folder, made by the installed `graphify` tool right on this Mac. No model takes part, so it costs no tokens.
public struct FolderMap: Sendable {
    /// Main parts and the most connected names.
    public var summary: String
    public var page: URL?
    var graph: URL
}

public enum Graphify {
    static let installCommand = "uv tool install graphifyy"
    /// Kept with OnZy's data, so the user's folder stays untouched.
    static func home(_ folder: URL) -> URL {
        let key = SHA256.hash(data: Data(folder.standardizedFileURL.path.utf8)).prefix(8).map { String(format: "%02x", $0) }.joined()
        return Storage.root.appendingPathComponent("grafy/\(key)")
    }

    @Sendable public static func map(_ folder: URL) async throws -> FolderMap {
        guard let exe = Tools.find("graphify") else { throw ProviderError("Graphify není nainstalovaný. Nainstalujete ho v Terminálu: \(installCommand)") }
        let home = home(folder)
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        // Unchanged files come from its cache. The map is only OnZy's, so it may also shrink (--force).
        guard !AgentPaths.protected(folder) else { throw ProviderError("Chráněná složka.") }
        let profile = try AgentPaths.profile(root:folder,full:false,restrictWrites:false)
        let out = try await ProcessRunner(URL(fileURLWithPath:"/usr/bin/sandbox-exec"), ["-p",profile,exe.path,"update", folder.path, "--force"], cwd: home, environment: ["GRAPHIFY_OUT": home.path, "GRAPHIFY_NO_TIPS": "1"]).run(input: "", timeout: 600)
        try Task.checkCancellation()
        let graph = home.appendingPathComponent("graph.json"), page = home.appendingPathComponent("graph.html")
        guard out.status == 0, FileManager.default.fileExists(atPath: graph.path),
              let report = try? String(contentsOf: home.appendingPathComponent("GRAPH_REPORT.md"), encoding: .utf8) else {
            throw ProviderError("Graphify mapu nevytvořil: \((out.stderr + "\n" + out.lines.joined(separator: "\n")).trimmingCharacters(in: .whitespacesAndNewlines).suffix(300))")
        }
        return FolderMap(summary: summary(report), page: FileManager.default.fileExists(atPath: page.path) ? page : nil, graph: graph)
    }

    /// Nil when nothing in the map matches.
    @Sendable public static func ask(_ map: FolderMap, _ words: String) async throws -> String? {
        guard let exe = Tools.find("graphify") else { return nil }
        let question = String(words.drop { $0 == "-" || $0.isWhitespace })
        let out = try await ProcessRunner(exe, ["query", question, "--budget", "3000", "--graph", map.graph.path], cwd: map.graph.deletingLastPathComponent()).run(input: "", timeout: 60)
        try Task.checkCancellation()
        let text = out.lines.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
        return out.status == 0 && !text.isEmpty ? String(text.prefix(16_000)) : nil
    }

    static func summary(_ report: String) -> String {
        let sections = report.components(separatedBy: "\n## ").dropFirst()
        return String(sections.filter { s in ["Summary", "Community Hubs", "God Nodes"].contains { s.hasPrefix($0) } }.map { "## " + $0.trimmingCharacters(in: .whitespacesAndNewlines) }.joined(separator: "\n\n").prefix(6000))
    }
}
