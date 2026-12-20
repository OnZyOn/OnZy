import Foundation
import Testing
@testable import OnZyCore

private func place(_ names: String...) throws -> (base: URL, folders: [URL]) {
    let base = FileManager.default.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    let folders = names.map { base.appendingPathComponent($0, isDirectory: true) }
    for url in folders { try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true) }
    return (base, folders)
}

@Test func nestedFoldersStayOnce() throws {
    let a = URL(fileURLWithPath: "/a"), inner = URL(fileURLWithPath: "/a/b"), other = URL(fileURLWithPath: "/ab")
    #expect(FolderList.adding([inner, other, a], to: []).map(\.path) == ["/a", "/ab"])
    #expect(FolderList.adding([inner, a], to: [a]).map(\.path) == ["/a"])
    #expect(FolderList.labels([URL(fileURLWithPath: "/x/web"), URL(fileURLWithPath: "/y/web"), a]) == ["/x/web", "/y/web", "a"])
}

@Test func severalFoldersAreTakenBackTogether() throws {
    let (base, folders) = try place("web", "api")
    defer { try? FileManager.default.removeItem(at: base) }
    let one = folders[0].appendingPathComponent("a.txt"), two = folders[1].appendingPathComponent("b.txt")
    try Data("1".utf8).write(to: one); try Data("1".utf8).write(to: two)
    let backup = try ProjectBackups(projects: folders, id: UUID(), storage: base.appendingPathComponent("store"))
    try backup.capture()
    try Data("2".utf8).write(to: one); try Data("2".utf8).write(to: two)
    try Data("x".utf8).write(to: folders[1].appendingPathComponent("new.txt"))
    #expect(try backup.finish() == ["• web/a.txt", "• api/b.txt", "+ api/new.txt"])
    // A later change in one folder stops the whole thing.
    try Data("3".utf8).write(to: two)
    #expect(throws: (any Error).self) { try backup.restore() }
    #expect(try String(contentsOf: one, encoding: .utf8) == "2")
    try Data("2".utf8).write(to: two)
    try backup.restore()
    #expect(try String(contentsOf: one, encoding: .utf8) == "1")
    #expect(try String(contentsOf: two, encoding: .utf8) == "1")
    #expect(!FileManager.default.fileExists(atPath: folders[1].appendingPathComponent("new.txt").path))
}

@Test(.enabled(if: canConfine, nestedReason)) func agentWorksInAttachedFoldersOnly() async throws {
    let (base, folders) = try place("web", "my api", "private")
    // Commands may write to the temporary folder, so the check outside needs another place.
    let outside = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".onzy-test-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: base); try? FileManager.default.removeItem(at: outside) }
    func agent(_ more: [URL]) -> AgentTools {
        AgentTools(root: folders[0], more: more, access: .workspace, settings: Settings(), audit: AgentAudit(file: base.appendingPathComponent("log")), approve: { _ in false }, device: { _ in "" })
    }
    let tools = agent([folders[1]]), file = folders[1].appendingPathComponent("x.txt")
    #expect(await !tools.call("write_text", ["path": file.path, "text": "hi"]).isError)
    #expect(await tools.call("read_text", ["path": file.path]).text.contains("hi"))
    #expect(await tools.call("write_text", ["path": folders[2].appendingPathComponent("x").path, "text": "hi"]).isError)
    let listed = await tools.call("terminal", ["command": "pwd; ls", "folder": folders[1].path])
    #expect(listed.text.contains("my api") && listed.text.contains("x.txt"))
    #expect(await tools.call("terminal", ["command": "ls", "folder": folders[2].path]).isError)
    _ = await tools.call("terminal", ["command": "touch '\(outside.path)'"])
    #expect(!FileManager.default.fileExists(atPath: outside.path))
    #expect(await agent([]).call("read_text", ["path": file.path]).isError)
    #expect(tools.tools.first { $0.name == "git" }?.properties["folder"] != nil)
    #expect(agent([]).tools.first { $0.name == "git" }?.properties["folder"] == nil)
}

@Test func confinedCommandsMayWriteToEveryFolder() throws {
    let profile = try AgentPaths.profile(root: URL(fileURLWithPath: "/a"), more: [URL(fileURLWithPath: "/b")], full: false)
    #expect(profile.contains("(subpath \"/a\") (subpath \"/b\")"))
}
