import Foundation
import Testing
@testable import OnZyCore

@Test func developmentApprovals() async {
    let name = "item/commandExecution/requestApproval"
    let command = ["command":"swift test"]
    let absent = await CodexProvider.approvalResult(name, command, ask: nil)
    let refused = await CodexProvider.approvalResult(name, command) { _ in false }
    let accepted = await CodexProvider.approvalResult(name, command) { $0.contains("swift test") }
    #expect(absent?.str("decision") == "decline")
    #expect(refused?.str("decision") == "decline")
    #expect(accepted?.str("decision") == "accept")
    let permission = await CodexProvider.approvalResult("item/permissions/requestApproval", ["permissions":["network":["enabled":true]]]) { _ in true }
    #expect(permission?.str("scope") == "turn")
    #expect(permission?.obj("permissions")?.obj("network")?["enabled"] as? Bool == true)
}

@Test func threadMustMatchGrant() {
    let root = URL(fileURLWithPath:"/example")
    var response: JSON = ["cwd":root.path, "model":"selected", "approvalsReviewer":"user", "approvalPolicy":"on-request",
                          "sandbox":["type":"workspaceWrite","networkAccess":false,"writableRoots":[String]()] as JSON]
    #expect(CodexProvider.validThread(response, model:"selected", cwd:root, write:true))
    #expect(!CodexProvider.validThread(response, model:"other", cwd:root, write:true))
    #expect(!CodexProvider.validThread(response, model:"selected", cwd:root, write:false))
    response["sandbox"] = ["type":"workspaceWrite","networkAccess":false,"writableRoots":["/"]] as JSON
    #expect(!CodexProvider.validThread(response, model:"selected", cwd:root, write:true))
}

@Test func restoreOnlyUnchangedSources() throws {
    let fm = FileManager.default
    let base = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    let project = base.appendingPathComponent("Project")
    try fm.createDirectory(at: project, withIntermediateDirectories:true)
    defer { try? fm.removeItem(at: base) }
    let original = project.appendingPathComponent("main.swift")
    let deleted = project.appendingPathComponent("old")
    let added = project.appendingPathComponent("new")
    try Data("a".utf8).write(to: original)
    try Data("b".utf8).write(to: deleted)
    let backup = try ProjectBackup(project: project, id: UUID(), storage:base.appendingPathComponent("store"))
    try backup.capture()
    try fm.removeItem(at: deleted)
    try Data("c".utf8).write(to: original)
    try Data("d".utf8).write(to: added)
    let changes = try backup.finish()
    #expect(changes == ["• main.swift","+ new","− old"])
    try Data("later".utf8).write(to: original)
    #expect(throws: (any Error).self) { try backup.restore() }
    #expect(fm.fileExists(atPath: added.path))
    try Data("c".utf8).write(to: original)
    try backup.restore()
    #expect(try Data(contentsOf: original) == Data("a".utf8))
    #expect(try Data(contentsOf: deleted) == Data("b".utf8))
    #expect(!fm.fileExists(atPath: added.path))
}

@Test func profilePriority() {
    var settings = Settings()
    settings.preferChatGPT = true
    let models = [ModelRef(.claude,"opus"),ModelRef(.chatgpt,"chosen")]
    let order = Router.arrange(models, role:.review, hard:false, settings:settings, busy:[], lastUsed:[:])
    #expect(order.first?.provider == .chatgpt)
}

@Test func browserAndProjectAreExclusive() async {
    let engine = Orchestrator(providers: [:], settings: Settings())
    let run = Run(task:"test",folder:FileManager.default.temporaryDirectory,skill:.playwright)
    let result = await engine.execute(run, statuses: [:])
    #expect(result.state == .failed)
    #expect(result.steps.isEmpty)
    let writer = await engine.develop(run, writer:ModelRef(.chatgpt,"chosen"), statuses:ready) { _ in true }
    #expect(writer.state == .failed)
    #expect(writer.steps.isEmpty)
}

@Test func browserHasSeparateHistory() {
    var local = Run(task:"project")
    local.result = "private"
    var web = Run(task:"web",following:[local])
    web.isolateBrowser(true,prior:[local])
    #expect(web.context == nil)
    web.result = "public"
    var next = Run(task:"more",following:[local,web])
    next.isolateBrowser(true,prior:[local,web])
    #expect(next.context?.contains("public") == true)
    #expect(next.context?.contains("private") == false)
}

@Test func claudeAgentUsesSelectedModel() async {
    let claude = FakeProvider(.claude) { model, system, _ in
        #expect(model == "sonnet")
        #expect(system.contains(Access.full.rawValue))
        return answer(.claude, model, system)
    }
    var settings = Settings()
    settings.effort = .medium
    let engine = Orchestrator(providers: [.claude: claude], settings: settings)
    let run = Run(task: "test", folder: FileManager.default.temporaryDirectory)
    let ref = ModelRef(.claude, "sonnet")
    let tools = ToolAccess(url: "http://localhost", token: "test")
    let result = await engine.develop(run, writer: ref, statuses: ready, access: .full, localTools: tools) { _ in false }
    #expect(result.state == .done)
    #expect(result.steps.first?.pinned == ref)
}

/// Fake apps and a fake opener; the real ones are left alone.
private struct FakeApps {
    let base = FileManager.default.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("onzy live \(UUID().uuidString)")
    var app: URL { base.appendingPathComponent("Apps/Fake.app") }
    var new: URL { base.appendingPathComponent("Build/Fake.app") }
    let resume = LiveUpdate.Resume(thread: UUID(), run: UUID(), draft: "rozepsáno", keepAwake: true)
    var update: LiveUpdate
    init(opener: String) throws {
        let fm = FileManager.default, store = base.appendingPathComponent("Data")
        update = LiveUpdate(app: base.appendingPathComponent("Apps/Fake.app"), storage: store)
        try fm.createDirectory(at: store, withIntermediateDirectories: true)
        try bundle(app, "old", "test.fake"); try bundle(new, "new", "test.fake")
        let script = base.appendingPathComponent("opener")
        try Data("#!/bin/zsh\nprint -r -- \"$1\" >> '\(base.path)/opened'\n\(opener)\n".utf8).write(to: script)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: script.path)
        update.opener = script.path; update.patience = 1
    }
    func bundle(_ url: URL, _ version: String, _ id: String) throws {
        let contents = url.appendingPathComponent("Contents")
        try FileManager.default.createDirectory(at: contents, withIntermediateDirectories: true)
        try PropertyListSerialization.data(fromPropertyList: ["CFBundleIdentifier": id], format: .xml, options: 0).write(to: contents.appendingPathComponent("Info.plist"))
        try Data(version.utf8).write(to: contents.appendingPathComponent("version"))
    }
    func version(_ url: URL) -> String? { try? String(contentsOf: url.appendingPathComponent("Contents/version"), encoding: .utf8) }
    /// The app that "quits" is a short sleep.
    func swap() throws {
        let old = Process(); old.executableURL = URL(fileURLWithPath: "/bin/sleep"); old.arguments = ["0.3"]
        try old.run()
        let helper = try update.schedule(new, resume: resume, pid: old.processIdentifier)
        #expect(version(app) == "old")
        old.waitUntilExit(); helper.waitUntilExit()
    }
}

@Test func newVersionReplacesTheOldOne() throws {
    var fake = try FakeApps(opener: "")
    defer { try? FileManager.default.removeItem(at: fake.base) }
    // The opened app reports that it runs.
    let script = URL(fileURLWithPath: fake.update.opener)
    try Data("#!/bin/zsh\n/bin/rm '\(fake.update.mark.path)'\n".utf8).write(to: script)
    fake.update.patience = 5
    try fake.swap()
    #expect(fake.version(fake.app) == "new" && fake.version(fake.update.previous) == "old")
    #expect(!FileManager.default.fileExists(atPath: fake.new.path))
    #expect(fake.update.pending() == nil)
}

@Test func brokenVersionIsTakenBack() throws {
    let fake = try FakeApps(opener: "")
    defer { try? FileManager.default.removeItem(at: fake.base) }
    try fake.swap()
    #expect(fake.version(fake.app) == "old")
    let opened = try String(contentsOf: fake.base.appendingPathComponent("opened"), encoding: .utf8)
    #expect(opened.split(separator: "\n").count == 2)
    let pending = fake.update.pending()
    #expect(pending?.failed == true && pending?.resume == fake.resume)
    fake.update.confirm()
    #expect(fake.update.pending() == nil)
}

@Test func anotherAppIsNeverInstalled() throws {
    let fake = try FakeApps(opener: "")
    defer { try? FileManager.default.removeItem(at: fake.base) }
    try fake.bundle(fake.new, "new", "test.other")
    #expect(throws: (any Error).self) { try fake.update.schedule(fake.new, resume: fake.resume) }
    #expect(fake.version(fake.app) == "old" && fake.update.pending() == nil)
}

@Test func onlyAppSourcesNeedANewVersion() {
    #expect(SelfDevelopment.affectsApp(["• README.md", "+ Sources/OnZy/New.swift"]))
    #expect(SelfDevelopment.affectsApp(["• Package.swift"]))
    #expect(!SelfDevelopment.affectsApp(["• README.md", "• Tests/OnZyCoreTests/CoreTests.swift"]))
    #expect(!SelfDevelopment.affectsApp([]))
}
