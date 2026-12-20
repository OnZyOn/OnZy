// Small command line front end: checks logins and limits, or runs a task, without the window.
// Arguments that are picture files become photos of the task. Options: --skill grilling|domainModeling|graphify|playwright,
// --folder <path>, --allow <host[:port]> (a site Playwright may open).
import OnZyCore
import Foundation

let providers = allProviders.filter { !Store().loadSettings().isOff($0.key) }
var statuses: [ProviderID: ProviderStatus] = [:]
for (id, p) in providers { statuses[id] = await p.status() }
for id in ProviderID.allCases where statuses[id] != nil {
    print(id.name, statuses[id]!.state, statuses[id]!.plan ?? "", statuses[id]!.models ?? [])
    for w in statuses[id]!.windows { print("  ", w.title, w.usedPercent, w.resetsAt?.formatted() ?? "-") }
}
var arguments = Array(CommandLine.arguments.dropFirst())
func option(_ name: String) -> String? {
    guard let i = arguments.firstIndex(of: name), i + 1 < arguments.count else { return nil }
    defer { arguments.removeSubrange(i...i + 1) }
    return arguments[i + 1]
}
let skill = option("--skill").flatMap(Skill.init(rawValue:)), folder = option("--folder").map { URL(fileURLWithPath: $0) }, site = option("--allow")
let files = arguments.filter { ["jpg", "jpeg", "png", "heic"].contains(($0 as NSString).pathExtension.lowercased()) && FileManager.default.fileExists(atPath: $0) }
let task = arguments.filter { !files.contains($0) }.joined(separator: " ")
if arguments.contains("--all-models") {
    let store = Store()
    var orchestrator = Orchestrator(providers: providers, settings: store.loadSettings(), onUsage: { _, usage in
        for (model, u) in usage { try? store.append(UsageEvent(model: model, usage: u)) }
    })
    orchestrator.lastUsed = lastUse(store.loadUsage())
    let run = await orchestrator.checkAll(statuses: statuses)
    try? store.save(run)
    print("\n" + run.result)
    exit(run.steps.allSatisfy { $0.state == .done } ? 0 : 1)
}
if !task.isEmpty {
    let store = Store()
    let photos = try files.map { try store.addPhoto(Data(contentsOf: URL(fileURLWithPath: $0))) }
    var orchestrator = Orchestrator(providers: providers, settings: store.loadSettings(), onUsage: { _, usage in
        for (model, u) in usage { try? store.append(UsageEvent(model: model, usage: u)) }
    })
    orchestrator.lastUsed = lastUse(store.loadUsage())
    let initial = Run(task: task, folder: folder, photos: photos, skill: skill)
    var playwright: Playwright?, server: ToolServer?
    if skill == .playwright {
        let browser = try Playwright(shots: store.shotFolder(initial.id), onShot: { print("snímek:", $0.path) }) { asked, _ in asked == site }
        let tools = ToolServer(tools: Playwright.tools) { await browser.call($0, $1) }
        orchestrator.tools = try await tools.start()
        playwright = browser; server = tools
    }
    let run = await orchestrator.execute(initial, statuses: statuses)
    server?.stop(); await playwright?.close()
    try? store.save(run)
    for s in run.steps { print("\n[\(s.state.rawValue)] \(s.role.name): \(s.title) | \(s.model?.label ?? "-") | \(s.usage.total) tokenů", s.notes) }
    for draft in run.drafts ?? [] { print("\nNÁVRH \(draft.path):\n\(draft.text)") }
    print("\nKONTROLA:\n\(run.reviewNotes)\n\nVÝSLEDEK:\n\(run.result)\n\(run.error ?? "")")
}
