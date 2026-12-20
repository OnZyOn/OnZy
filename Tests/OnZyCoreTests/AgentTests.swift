import Foundation
import Testing
@testable import OnZyCore

/// These tests start a sandbox themselves, which macOS refuses inside the one OnZy's agent runs in.
let canConfine = ProcessInfo.processInfo.environment["ONZY_SANDBOX"] == nil
let nestedReason: Comment = "Uvnitř sandboxu OnZy nejde spustit další sandbox."

@Test func priorityHysteresisAndFallback() {
    var settings = Settings()
    settings.migrate()
    var states = ready
    states[.copilot] = .init(state:.ready, models:["auto"])
    func update(_ id: ProviderID, _ period: String, _ amount: Double) {
        var next = ProviderStatus(state:.ready,windows:[.init(id:period,title:period,usedPercent:amount)])
        next.reconcile(states[id])
        states[id] = next
    }
    func primary() -> ProviderID? { Router.choose(.review,settings:settings,statuses:states).models.first?.provider }
    #expect(primary() == .chatgpt)
    update(.chatgpt,"5h",95)
    #expect(primary() == .claude)
    update(.chatgpt,"5h",90)
    #expect(primary() == .claude)
    update(.claude,"7d",96)
    // Medium never falls back to free models.
    #expect(primary() == nil)
    update(.chatgpt,"5h",89.9)
    #expect(primary() == .chatgpt)
}

@Test func effortRolesAndMigration() throws {
    var s = try JSONDecoder().decode(Settings.self,from:Data(#"{"routing":{},"profile":"Úsporný","preferChatGPT":true,"limitThreshold":80}"#.utf8))
    s.migrate()
    #expect(s.effort == .free && s.priority == .chatgpt)
    var states = ready
    states[.copilot] = .init(state:.ready,models:["auto"])
    let strong = ["opus","sonnet","astra","sol"], thrifty = ["sonnet","terra","haiku","luna"]
    func uses(_ ref: ModelRef, _ names: [String]) -> Bool { names.contains { ref.model.split(separator:"-").contains(Substring($0)) } }
    // Free prefers free models; paid ones that use fewer tokens are only a backup.
    for role in Role.settable {
        let models = Router.choose(role,settings:s,statuses:states).models
        if role == .photos { #expect(!models.isEmpty && models.allSatisfy { !$0.provider.isFree && uses($0,thrifty) }) }
        else { #expect(models.first?.provider.isFree == true && models.filter { !$0.provider.isFree }.allSatisfy { uses($0,thrifty) }, "\(role)") }
    }
    s.effort = .medium
    for role in Role.settable {
        let models = Router.choose(role,settings:s,statuses:states).models
        #expect(models.first?.provider == .chatgpt && models.allSatisfy { !$0.provider.isFree && uses($0,thrifty) }, "\(role)")
    }
    s.effort = .high
    s.priority = .claude
    for role in Role.settable {
        let models = Router.choose(role,settings:s,statuses:states).models
        #expect(models.first?.provider == .claude && models.allSatisfy { !$0.provider.isFree && uses($0,strong) }, "\(role)")
    }
    #expect(Router.choose(.review,settings:s,statuses:states).models.first == ModelRef(.claude,"opus"))
    #expect(Effort.allCases.map(\.reasoning) == ["low","medium","high"])
}

@Test func componentPolicyAndRisks() throws {
    let fm = FileManager.default
    let base = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    let root = base.appendingPathComponent("src")
    try fm.createDirectory(at:root,withIntermediateDirectories:true)
    defer { try? fm.removeItem(at:base) }
    try fm.createSymbolicLink(at:root.appendingPathComponent("link"),withDestinationURL:base)
    for path in ["../src2/file","link/new",".ssh/id",".GNUPG/secret","Library/Keychains/db"] {
        #expect(throws:(any Error).self) { try AgentPaths.resolve(path,root:root,access:.workspace) }
    }
    #expect(throws:(any Error).self) { try AgentPaths.resolve("~/.ssh",root:root,access:.full) }
    #expect(try AgentPaths.resolve(".ssh-example",root:root,access:.workspace).lastPathComponent == ".ssh-example")
    #expect(Risk.command("rm old") == .irreversible)
    #expect(Risk.command("git status") == .read)
    #expect(Risk.command("swift test") == .execute)
    #expect(Risk.command("cat ~/.ssh/id") == .blocked)
    #expect(Access.allCases.map(\.sandbox) == ["read-only","workspace-write","danger-full-access"])
}

@Test(.enabled(if: canConfine, nestedReason)) func agentSandboxAndReadOnlyThread() async throws {
    let root = FileManager.default.temporaryDirectory.resolvingSymlinksInPath()
    let response: JSON = ["sandbox":["type":"readOnly"],"approvalPolicy":"never"]
    #expect(CodexProvider.validThread(response,model:"test",cwd:root,write:false))
    let profile = try AgentPaths.profile(root:root,full:false)
    let out = try await ProcessRunner(URL(fileURLWithPath:"/usr/bin/sandbox-exec"),["-p",profile,"/bin/echo","OK"]).run(input:"",timeout:5)
    #expect(out.lines == ["OK"],"\(out.stderr)")
}

@Test func retentionAndSensitiveFiles() throws {
    let fm = FileManager.default
    let base = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    let root = base.appendingPathComponent("src")
    let store = base.appendingPathComponent("store")
    try fm.createDirectory(at:root.appendingPathComponent(".ssh"),withIntermediateDirectories:true)
    defer { try? fm.removeItem(at:base) }
    try Data("ignore".utf8).write(to:root.appendingPathComponent(".ssh/file"))
    let id = UUID()
    let backup = try ProjectBackup(project:root,id:id,storage:store)
    try backup.capture()
    let directory = store.appendingPathComponent("Versions/\(id)")
    #expect(!fm.fileExists(atPath:directory.appendingPathComponent("before/.ssh/file").path))
    try ProjectBackup.prune(storage:store,now:Date().addingTimeInterval(31*86400))
    #expect(!fm.fileExists(atPath:directory.path))
    try backup.capture()
    try ProjectBackup.prune(storage:store,cap:1)
    #expect(!fm.fileExists(atPath:directory.path))
}

@Test func remoteMCPRequiresSecureAddress() throws {
    #expect(throws:(any Error).self) { try MCPConnection("http://example.org") }
    #expect(throws:(any Error).self) { try MCPConnection("https://example.org/?token=test") }
    let endpoint = try MCPConnection("https://example.org/mcp")
    #expect(endpoint.arguments.contains("mcp_oauth_credentials_store=\"keyring\""))
}

@Test(.enabled(if: canConfine, nestedReason)) func localAgentRoundTrip() async throws {
    let fm = FileManager.default
    let base = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    let root = base.appendingPathComponent("src")
    try fm.createDirectory(at:root,withIntermediateDirectories:true)
    defer { try? fm.removeItem(at:base) }
    let log = base.appendingPathComponent("audit")
    let audit = AgentAudit(file:log)
    var settings = Settings()
    settings.confirmEveryTool = true
    let agent = AgentTools(root:root,access:.workspace,settings:settings,audit:audit,approve:{ !$0.contains("deny.txt") },device:{ _ in "test" })
    let backup = try ProjectBackup(project:root,id:UUID(),storage:base.appendingPathComponent("snapshots"))
    try backup.capture()
    let denied = await agent.call("write_text",["path":"deny.txt","text":"deny"])
    #expect(denied.isError)
    let write = await agent.call("write_text",["path":"test.txt","text":"hello"])
    #expect(!write.isError)
    let read = await agent.call("terminal",["command":"cat test.txt"])
    #expect(read.text.contains("hello"),"\(read.text)")
    await agent.stop()
    let stopped = await agent.call("write_text",["path":"more.txt","text":"more"])
    #expect(stopped.isError)
    #expect(try backup.finish() == ["+ test.txt"])
    try backup.restore()
    #expect(!fm.fileExists(atPath:root.appendingPathComponent("test.txt").path))
    let events = try String(contentsOf:log,encoding:.utf8)
    #expect(!events.contains("hello") && events.contains("terminal"))
}

@Test func copilotUsesOnlyExplicitWindows() {
    #expect(CopilotProvider.windows(["rateLimits":["session":["usedPercent":70]]]).isEmpty)
    let result = CopilotProvider.windows(["rateLimits":["weekly":["usedPercent":42,"resetsAt":1700000000]]])
    #expect(result.first?.period == "7d" && result.first?.usedPercent == 42)
}

@Test func wholeMacWritesOutsideOnlyAfterConsent() async throws {
    let fm = FileManager.default
    let base = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    let project = base.appendingPathComponent("Project")
    try fm.createDirectory(at:project,withIntermediateDirectories:true)
    defer { try? fm.removeItem(at:base) }
    let file = base.appendingPathComponent("External/example.txt")
    let audit = AgentAudit(file:base.appendingPathComponent("audit"))
    func tools(_ access: Access, _ consent: Bool) -> AgentTools {
        AgentTools(root:project,access:access,settings:Settings(),audit:audit,approve:{ _ in consent },device:{ _ in "" })
    }
    let params = ["path":file.path,"text":"first"]
    let scoped = await tools(.workspace,true).call("write_text",params)
    let denied = await tools(.full,false).call("write_text",params)
    #expect(scoped.isError && denied.isError)
    #expect(!fm.fileExists(atPath:file.path))
    let full = tools(.full,true)
    let created = await full.call("write_text",params)
    #expect(!created.isError)
    #expect(try String(contentsOf:file,encoding:.utf8) == "first")
    let changed = await full.call("write_text",["path":file.path,"text":"changed"])
    #expect(!changed.isError)
    #expect(try String(contentsOf:file,encoding:.utf8) == "changed")
    let blocked = await full.call("write_text",["path":base.appendingPathComponent(".ssh/example").path,"text":"blocked"])
    #expect(blocked.isError)
    try fm.createSymbolicLink(at:base.appendingPathComponent("alias"),withDestinationURL:base.appendingPathComponent(".gnupg"))
    let linked = await full.call("write_text",["path":base.appendingPathComponent("alias/file").path,"text":"blocked"])
    #expect(linked.isError)
}

@Test(.enabled(if: canConfine, nestedReason)) func workspaceRunsRoutineCommandsAutomatically() async throws {
    let fm = FileManager.default
    let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    try fm.createDirectory(at:root,withIntermediateDirectories:true)
    defer { try? fm.removeItem(at:root) }
    let audit = AgentAudit(file:root.appendingPathComponent("audit"))
    func agent(_ access: Access, confirm: Bool = false) -> AgentTools {
        var settings = Settings()
        if confirm { settings.confirmEveryTool = true }
        return AgentTools(root:root,access:access,settings:settings,audit:audit,approve:{ _ in false },device:{ _ in "" })
    }
    let automatic = agent(.workspace)
    let write = await automatic.call("write_text",["path":"sample.txt","text":"sample"])
    #expect(!write.isError)
    let command = ["command":"cat sample.txt"]
    let read = await automatic.call("terminal",command)
    #expect(read.text.contains("sample"))
    let git = await automatic.call("git",["arguments":"--version"])
    #expect(git.text.contains("git version"))
    let risky = await automatic.call("terminal",["command":"echo reset"])
    let manual = await agent(.workspace,confirm:true).call("terminal",command)
    let full = await agent(.full).call("terminal",command)
    #expect(risky.isError && manual.isError && full.isError)
}

/// Compilers write to the temporary folder first; with a /var rule the kernel refused and swiftc ended with "permissionDenied".
@Test(.enabled(if: canConfine, nestedReason)) func confinedCommandsCanUseTheTemporaryFolder() async throws {
    let fm = FileManager.default
    let base = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString), root = base.appendingPathComponent("project")
    try fm.createDirectory(at:root,withIntermediateDirectories:true)
    defer { try? fm.removeItem(at:base) }
    let outside = fm.homeDirectoryForCurrentUser.appendingPathComponent("onzy-test-" + UUID().uuidString)
    defer { try? fm.removeItem(at:outside) }
    let profile = try AgentPaths.profile(root:root,full:false)
    func run(_ command: String) async throws -> ProcessRunner.Output {
        try await ProcessRunner(URL(fileURLWithPath:"/usr/bin/sandbox-exec"),["-p",profile,"/bin/zsh","-f","-c",command],cwd:root).run(input:"",timeout:30)
    }
    let allowed = try await run("d=$(mktemp -d) && rmdir $d && echo ano > soubor && swiftc -print-target-info")
    #expect(allowed.status == 0,"\(allowed.stderr)")
    #expect(allowed.lines.contains { $0.contains("compilerVersion") })
    let refused = try await run("echo ne > '\(outside.path)'")
    #expect(refused.status != 0)
    #expect(!fm.fileExists(atPath:outside.path))
}
