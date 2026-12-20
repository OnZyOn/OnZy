import Foundation
import Testing
@testable import OnZyCore

@Test func threeModesAndApprovalPolicies() {
    #expect(Access.allCases.map(\.approvalPolicy) == ["never","on-request","on-request"])
    #expect(Access.allCases.map(\.sandbox) == ["read-only","workspace-write","danger-full-access"])
    for mode in Access.allCases {
        let type = mode == .full ? "dangerFullAccess" : mode == .read ? "readOnly" : "workspaceWrite"
        let root = URL(fileURLWithPath:"/example")
        var response: JSON = ["sandbox":["type":type,"networkAccess":false,"writableRoots":[String]()] as JSON,
                              "cwd":root.path,"model":"chosen","approvalsReviewer":"user","approvalPolicy":mode.approvalPolicy]
        #expect(CodexProvider.validThread(response,model:"chosen",cwd:root,write:mode != .read,full:mode == .full))
        response["approvalPolicy"] = mode == .read ? "on-request" : "never"
        #expect(!CodexProvider.validThread(response,model:"chosen",cwd:root,write:mode != .read,full:mode == .full))
        #expect(Orchestrator.instructions(for:mode).contains("pouze číst") == (mode == .read))
    }
}

@Test func commandAndFileRequestsAreOneShot() async {
    for name in ["item/commandExecution/requestApproval","item/fileChange/requestApproval"] {
        let params: JSON = ["itemId":"item-31","reason":"test"]
        let yes = await CodexProvider.approvalResult(name,params) { $0.contains("item-31") }
        let no = await CodexProvider.approvalResult(name,params) { _ in false }
        let absent = await CodexProvider.approvalResult(name,params,ask:nil)
        #expect(yes?.str("decision") == "accept")
        #expect(no?.str("decision") == "decline")
        #expect(absent?.str("decision") == "decline")
    }
}

@Test func isolatedFirstLaunchCopy() throws {
    let fm = FileManager.default
    let base = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? fm.removeItem(at:base) }
    let old = base.appendingPathComponent("OnZy"), new = base.appendingPathComponent("OnZy 0.3")
    let store = Store(root:old)
    var settings = Settings()
    settings.whip = false
    try store.save(settings)
    try store.save([SavedPrompt(text:"old")])
    let photo = old.appendingPathComponent("photos/one.jpg")
    try fm.createDirectory(at:photo.deletingLastPathComponent(),withIntermediateDirectories:true)
    try Data("photo".utf8).write(to:photo)
    var run = Run(task:"history",photos:[photo])
    run.state = .done
    run.shots = [old.appendingPathComponent("snimky/shot.png")]
    run.map = old.appendingPathComponent("grafy/graph.html")
    try store.save(run)
    try Storage.migrate(from:old,to:new)
    let migrated = Store(root:new)
    let copy = try #require(migrated.loadRuns().first)
    #expect(copy.id == run.id)
    #expect(copy.photos?.first?.path == new.appendingPathComponent("photos/one.jpg").path)
    #expect(copy.shots?.first?.path == new.appendingPathComponent("snimky/shot.png").path)
    #expect(copy.map?.path == new.appendingPathComponent("grafy/graph.html").path)
    #expect(migrated.loadSettings().whip == false)
    #expect(migrated.loadPrompts().first?.text == "old")
    try migrated.save([SavedPrompt(text:"new")])
    try fm.removeItem(at:new.appendingPathComponent("photos/one.jpg"))
    try Storage.migrate(from:old,to:new)
    #expect(migrated.loadPrompts().first?.text == "new")
    #expect(store.loadPrompts().first?.text == "old")
    #expect(try Data(contentsOf:photo) == Data("photo".utf8))
    #expect(!fm.fileExists(atPath:new.appendingPathComponent("photos/one.jpg").path))
}

@Test func gitRestoreKeepsBranchAndIndex() async throws {
    let fm = FileManager.default
    let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    defer { try? fm.removeItem(at:root) }
    for dir in ["Sources","Tests","Resources","scripts"] {
        try fm.createDirectory(at:root.appendingPathComponent(dir),withIntermediateDirectories:true)
        try Data("start".utf8).write(to:root.appendingPathComponent(dir + "/file"))
    }
    for file in ["Package.swift","README.md",".gitignore"] { try Data().write(to:root.appendingPathComponent(file)) }
    func git(_ args:[String]) async throws -> String {
        let output = try await ProcessRunner(URL(fileURLWithPath:"/usr/bin/git"),args,cwd:root).run(input:"",timeout:15)
        guard output.status == 0 else { throw ProviderError(output.stderr) }
        return output.lines.joined(separator:"\n")
    }
    _ = try await git(["init","-q"])
    _ = try await git(["config","user.name","Test"])
    _ = try await git(["config","user.email","test@localhost"])
    _ = try await git(["add","."])
    _ = try await git(["commit","-qm","start"])
    let head = try await git(["rev-parse","HEAD"])
    let file = root.appendingPathComponent("Sources/file")
    try Data("staged".utf8).write(to:file)
    _ = try await git(["add","Sources/file"])
    try Data("before".utf8).write(to:file)
    let project = SelfDevelopment(root:root)
    try await project.checkpoint()
    try Data("after".utf8).write(to:file)
    let added = root.appendingPathComponent("Tests/new")
    try Data().write(to:added)
    _ = try await project.restore()
    #expect(try Data(contentsOf:file) == Data("before".utf8))
    #expect(!fm.fileExists(atPath:added.path))
    let check = try await git(["rev-parse","HEAD"])
    let staged = try await git(["show",":Sources/file"])
    #expect(check == head && staged == "staged")
    _ = try await project.restore()
    #expect(try Data(contentsOf:file) == Data("after".utf8))
    #expect(fm.fileExists(atPath:added.path))
}
