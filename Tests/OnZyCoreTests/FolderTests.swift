import Foundation
import Testing
@testable import OnZyCore

private func done(_ task: String, _ result: String, web: Bool = false, at time: Double = 0) -> Run {
    var run = Run(task: task)
    run.result = result; run.state = .done; run.createdAt = Date(timeIntervalSince1970: time)
    if web { run.browserTask = true }
    return run
}

@Test func taskIsInOneFolderAtMost() throws {
    var folders = [TaskFolder(name: "A"), TaskFolder(name: "B/../x")]
    let task = UUID()
    folders.move(task, to: folders[0].id); folders.move(task, to: folders[1].id)
    #expect(folders[0].threads.isEmpty && folders[1].threads == [task])
    folders.move(task, to: UUID())
    #expect(folders.of(task)?.id == folders[1].id)
    #expect(!folders[1].workspace.contains("/") && !folders[1].workspace.contains(".."))
    #expect(TaskFolder(name: "Zkouška složek").workspace.hasPrefix("Zkouska-slozek-"))
    let store = Store(root: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString))
    defer { try? FileManager.default.removeItem(at: store.root) }
    try store.save(folders)
    #expect(store.loadFolders() == folders)
    folders.move(task, to: nil)
    #expect(folders.of(task) == nil)
}

@Test func onlyTasksOfTheSameFolderAreKnown() {
    let a = done("jahoda", "cervena"), b = done("malina", "ruzova", at: 1), other = done("uhli", "cerna"), web = done("stranka", "z webu", web: true), loose = done("volny", "x")
    var folders = [TaskFolder(name: "Ovoce"), TaskFolder(name: "Paliva")]
    for run in [a, b, web] { folders.move(run.id, to: folders[0].id) }
    folders.move(other.id, to: folders[1].id)
    let runs = [b, a, other, web, loose]
    func text(_ thread: UUID?, _ folder: UUID?, everywhere: Bool = false, web: Bool = false) -> String {
        RelatedTasks(of: thread, in: folder, folders: folders, runs: runs, everywhere: everywhere, web: web).summary(tool: false) ?? ""
    }
    let inside = text(a.id, folders[0].id)
    #expect(inside.contains("ruzova") && !inside.contains("cervena") && !inside.contains("cerna") && !inside.contains("z webu"))
    #expect(text(nil, nil).isEmpty)
    let all = text(nil, nil, everywhere: true)
    #expect(all.contains("cerna") && all.contains("Složka úkolů: Paliva") && !all.contains("z webu"))
    #expect(text(nil, folders[0].id, web: true).contains("z webu") && !text(nil, folders[0].id, web: true).contains("ruzova"))
}

@Test func longTasksDoNotPushOutOthers() throws {
    let runs = (0..<5).map { done("ukol \($0)", $0 == 0 ? "kratky" : String(repeating: "x", count: 50_000), at: Double($0)) }
    var folders = [TaskFolder(name: "F")]
    for run in runs { folders.move(run.id, to: folders[0].id) }
    let related = RelatedTasks(of: nil, in: folders[0].id, folders: folders, runs: runs, everywhere: false, web: false)
    let text = try #require(related.summary(tool: true))
    #expect((0..<5).allSatisfy { text.contains("ukol \($0)") } && text.contains("kratky") && text.contains("read_task"))
    #expect(text.count < 26_500)
    #expect(related.texts.allSatisfy { $0.count < 51_000 } && related.texts[0].count > 50_000)
}

@Test func agentReadsARelatedTask() async {
    let log = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: log) }
    func agent(_ tasks: [String]) -> AgentTools {
        AgentTools(root: FileManager.default.temporaryDirectory, access: .workspace, settings: Settings(), tasks: tasks, audit: AgentAudit(file: log), approve: { _ in false }, device: { _ in "" })
    }
    let tools = agent(["prvni", "druhy"])
    #expect(await tools.call("read_task", ["number": "2"]).text.contains("druhy"))
    #expect(await tools.call("read_task", ["number": 1]).text.contains("prvni"))
    #expect(await tools.call("read_task", ["number": "3"]).isError)
    #expect(!agent([]).tools.contains { $0.name == "read_task" })
}

@Test func relatedTasksReachThePrompt() {
    var run = Run(task: "Nový")
    #expect(Prompts.brief(run) == "Nový")
    run.related = "jiny ukol"
    #expect(Prompts.brief(run).contains("jiny ukol") && Prompts.brief(run).hasSuffix("Nový"))
}
