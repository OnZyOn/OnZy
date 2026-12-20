import Foundation

public struct SelfDevelopment: Sendable {
    public static let project = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent("Documents/OnZy-0.3", isDirectory:true).resolvingSymlinksInPath()
    public let root: URL
    public init(root: URL = SelfDevelopment.project) { self.root = root }
    public var available: Bool {
        ["Package.swift","Sources/OnZy/OnZyApp.swift","scripts/test.sh","scripts/build-app.sh"].allSatisfy {
            FileManager.default.fileExists(atPath:root.appendingPathComponent($0).path)
        }
    }

    private func git(_ args: [String], index: URL? = nil) async throws -> String {
        let env = index.map { ["GIT_INDEX_FILE":$0.path] } ?? [:]
        let output = try await ProcessRunner(URL(fileURLWithPath:"/usr/bin/git"),args,cwd:root,environment:env)
            .run(input:"",timeout:120)
        try Task.checkCancellation()
        guard output.status == 0 else { throw ProviderError("Git • " + String(output.stderr.suffix(1800))) }
        return output.lines.joined(separator:"\n")
    }

    /// Keep the user's branch, staged changes and index intact. The temporary
    /// index also tracks new source files so restoring can remove additions.
    private func snapshot(_ index: URL) async throws -> String {
        let top = try await git(["rev-parse","--show-toplevel"])
        guard !top.isEmpty, URL(fileURLWithPath:top).resolvingSymlinksInPath().path == root.resolvingSymlinksInPath().path else {
            throw ProviderError("Kořen Git \(top) neodpovídá projektu \(root.path).")
        }
        _ = try await git(["read-tree","HEAD"],index:index)
        _ = try await git(["add","-A","--","Sources","Tests","Resources","scripts","Package.swift","README.md",".gitignore"],index:index)
        let tree = try await git(["write-tree"],index:index)
        return try await git(["commit-tree",tree,"-p","HEAD","-m","OnZy 0.3 • záloha zdrojů"])
    }

    private let ref = "refs/onzy/previous"
    public func checkpoint() async throws {
        let index = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at:index) }
        let commit = try await snapshot(index)
        _ = try await git(["update-ref","--create-reflog",ref,commit])
    }

    public func restore() async throws -> String {
        let index = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at:index) }
        let current = try await snapshot(index)
        let target: String
        if let saved = try? await git(["rev-parse","--verify",ref + "^{commit}"]) {
            target = saved
        } else {
            let tree = try await git(["rev-parse",current + "^{tree}"])
            let head = try await git(["rev-parse","HEAD^{tree}"])
            target = try await git(["rev-parse","--verify",tree == head ? "HEAD^" : "HEAD"])
        }
        // Keep the pre-restore snapshot reachable even if Git encounters a locked file.
        _ = try await git(["update-ref","--create-reflog",ref,current])
        _ = try await git(["restore","--source=" + target,"--worktree","--","Sources","Tests","Resources","scripts","Package.swift","README.md",".gitignore"],index:index)
        return "Zdroje obnoveny z " + target.prefix(10) + ". Předchozí stav je uložen v " + current.prefix(10) + "."
    }

    public enum Operation: String, Sendable {
        case test = "Spustit testy", build = "Sestavit novou verzi", restore = "Obnovit předchozí verzi"
    }
    /// New versions made in developer mode; the helper removes each one once it is in place.
    public static let liveBuilds = FileManager.default.urls(for:.cachesDirectory,in:.userDomainMask)[0].appendingPathComponent("onzy-03-live")
    /// Takes the list of changes from ProjectBackup.finish().
    public static func affectsApp(_ changes: [String]) -> Bool {
        changes.contains { change in ["Sources/","Resources/","scripts/","Package.swift"].contains { change.dropFirst(2).hasPrefix($0) } }
    }

    public func perform(_ action: Operation, output chosen: URL? = nil) async throws -> String {
        if action == .restore { return try await restore() }
        guard available else { throw ProviderError("Chybí zdrojové soubory v " + root.path) }
        let file = action == .build ? "build-app.sh" : "test.sh"
        let output = chosen ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications/OnZy Builds/\(UUID().uuidString)")
        let cache = FileManager.default.urls(for:.cachesDirectory,in:.userDomainMask)[0].appendingPathComponent("onzy-03-build")
        let runner = ProcessRunner(URL(fileURLWithPath:"/bin/zsh"),["scripts/" + file],cwd:root,
                                   environment:["ONZY_OUTPUT":output.path,"ONZY_BUILD":cache.path])
        let result = try await runner.run(input:"",timeout:1800)
        try Task.checkCancellation()
        let log = result.lines.joined(separator:"\n") + "\n" + result.stderr
        guard result.status == 0 else { throw ProviderError(String(log.suffix(5000))) }
        if action == .build {
            guard let path = result.lines.last(where:{ $0.hasPrefix("Hotovo: ") }),
                  FileManager.default.fileExists(atPath:String(path.dropFirst(8))) else { throw ProviderError("Sestavení nevrátilo cestu k aplikaci.") }
            return path
        }
        return "Testy dokončeny.\n" + String(log.suffix(3000))
    }
}
