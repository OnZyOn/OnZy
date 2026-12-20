import Foundation

/// A folder of tasks in the sidebar. Tasks in one folder know about each other.
public struct TaskFolder: Codable, Identifiable, Sendable, Equatable {
    public var id = UUID()
    public var name: String
    /// Conversations (Run.threadID); one belongs to one folder at most.
    public var threads: [UUID] = []
    public var collapsed = false
    /// Where tasks without a chosen project work, so folders do not meet on the disk either. Kept when the folder is renamed.
    public var workspace: String
    public init(name: String) {
        self.name = name
        // Plain letters only: some tools stumble over accents in paths.
        let plain = name.folding(options: .diacriticInsensitive, locale: nil).map { $0.isASCII && ($0.isLetter || $0.isNumber) ? $0 : "-" }
        workspace = String(String(plain).prefix(40)) + "-" + id.uuidString.prefix(8)
    }
    public func workspaceURL(_ root: URL = Storage.root) -> URL {
        root.deletingLastPathComponent().appendingPathComponent("OnZy 0.3 Projekty", isDirectory: true).appendingPathComponent(workspace, isDirectory: true)
    }
}

extension [TaskFolder] {
    public func of(_ thread: UUID?) -> TaskFolder? { thread.flatMap { id in first { $0.threads.contains(id) } } }
    /// nil takes the task out of every folder.
    public mutating func move(_ thread: UUID, to folder: UUID?) {
        guard folder == nil || contains(where: { $0.id == folder }), of(thread)?.id != folder else { return }
        for i in indices { self[i].threads.removeAll { $0 == thread } }
        if let i = firstIndex(where: { $0.id == folder }) { self[i].threads.append(thread) }
    }
}

/// What a task may know about the others.
public struct RelatedTasks: Sendable {
    struct Item: Sendable {
        let folder: String?
        let runs: [Run]
    }
    let items: [Item]
    let shared: Bool
    public var isEmpty: Bool { items.isEmpty }

    /// - Parameter thread: the task being worked on; nil for a new one.
    /// - Parameter web: Tasks that used a browser and the others never meet: a page must not get to local data and its text must not steer an agent.
    public init(of thread: UUID?, in folder: UUID?, folders: [TaskFolder], runs: [Run], everywhere: Bool, web: Bool) {
        shared = everywhere
        items = everywhere || folder != nil ? Self.collect(thread, folder, folders, runs, everywhere, web) : []
    }
    private static func collect(_ thread: UUID?, _ folder: UUID?, _ folders: [TaskFolder], _ runs: [Run], _ everywhere: Bool, _ web: Bool) -> [Item] {
        let mine = Set(folders.first { $0.id == folder }?.threads ?? [])
        var order: [UUID] = [], groups: [UUID: [Run]] = [:]
        for run in runs.sorted(by: { $0.createdAt > $1.createdAt }) where run.threadID != thread && (everywhere || mine.contains(run.threadID)) {
            guard (run.browserTask == true || run.skill == .playwright) == web, run.state != .running else { continue }
            if groups[run.threadID] == nil { order.append(run.threadID) }
            groups[run.threadID, default: []].insert(run, at: 0)
        }
        return order.map { Item(folder: folders.of($0)?.name, runs: groups[$0]!) }
    }

    private static func title(_ run: Run) -> String { String((run.task.split(separator: "\n").first.map(String.init) ?? run.task).prefix(100)) }
    private static func body(_ item: Item, _ limit: Int) -> String {
        Run.context(from: item.runs, limit: limit) ?? "<uzivatel>\n\(item.runs.last!.task.prefix(limit))\n</uzivatel>\n(bez výsledku)"
    }
    private func head(_ index: Int) -> String {
        let item = items[index], last = item.runs.last!
        var lines = ["### Úkol \(index + 1): \(Self.title(item.runs[0]))"]
        if shared { lines.append("Složka úkolů: \(item.folder ?? "žádná")") }
        lines.append("Zpráv: \(item.runs.count), naposledy \(last.createdAt.formatted(.iso8601.year().month().day()))")
        if let path = item.runs.last(where: { $0.folder != nil })?.folder?.path { lines.append("Pracoval v: \(path)") }
        let changes = item.runs.flatMap { $0.changes ?? [] }
        if !changes.isEmpty { lines.append("Změněné soubory: " + changes.suffix(15).joined(separator: ", ")) }
        return lines.joined(separator: "\n")
    }

    /// Every task is listed. The room is divided evenly, and what short ones leave goes to the long ones.
    public func summary(limit: Int = 24_000, detailed: Int = 30, tool: Bool) -> String? {
        guard !items.isEmpty else { return nil }
        let full = items.prefix(detailed).map { Self.body($0, .max).count }
        var room = limit, left = full.count, share = [Int](repeating: 0, count: full.count)
        for i in full.indices.sorted(by: { full[$0] < full[$1] }) {
            share[i] = min(full[i], room / left); room -= share[i]; left -= 1
        }
        let parts = items.prefix(200).indices.map { i in
            head(i) + (i < full.count ? "\n" + Self.body(items[i], share[i]) + (share[i] < full[i] ? "\n[jen část]" : "") : "")
        }
        return (tool ? "Úplné znění úkolu vrátí nástroj read_task podle čísla.\n\n" : "") + parts.joined(separator: "\n\n")
    }
    /// For the agent's read_task tool.
    public var texts: [String] { items.indices.map { head($0) + "\n" + Self.body(items[$0], .max) } }
}

extension Store {
    private var foldersFile: URL { root.appendingPathComponent("slozky.json") }
    public func loadFolders() -> [TaskFolder] { (try? JSONDecoder().decode([TaskFolder].self, from: Data(contentsOf: foldersFile))) ?? [] }
    public func save(_ folders: [TaskFolder]) throws { try JSONEncoder().encode(folders).write(to: foldersFile, options: .atomic) }
}
