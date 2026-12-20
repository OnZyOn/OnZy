import Foundation

public struct UsageEvent: Codable, Sendable {
    public var date: Date
    public var model: ModelRef
    public var usage: TokenUsage
    public init(date: Date = Date(), model: ModelRef, usage: TokenUsage) { self.date = date; self.model = model; self.usage = usage }
}

public struct SavedPrompt: Codable, Identifiable, Sendable, Equatable {
    public var id = UUID()
    public var text: String
    public init(text: String) { self.text = text }
}

public enum UsagePeriod: String, CaseIterable, Sendable, Identifiable {
    case day, month
    public var id: String { rawValue }
    public var name: String { self == .day ? "Dnes" : "Tento měsíc" }
}

public enum Storage {
    public static var root: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("OnZy 0.3")
    }
}

/// Plain files: one JSON per run, one appended line per token record.
public struct Store: Sendable {
    public let root: URL
    public private(set) var migrationIssue: String?
    public init(root: URL = Storage.root) {
        self.root = root
        if root == Storage.root {
            do { try Storage.migrate(from:Storage.previous,to:root) }
            catch { migrationIssue = "Přenos dat z 0.2 se nezdařil. Při dalším spuštění se zopakuje. " + error.localizedDescription }
        }
        try? FileManager.default.createDirectory(at: root.appendingPathComponent("runs"), withIntermediateDirectories: true)
    }
    private var usageFile: URL { root.appendingPathComponent("usage.jsonl") }
    private var settingsFile: URL { root.appendingPathComponent("settings.json") }
    public func shotFolder(_ run: UUID) -> URL { root.appendingPathComponent("snimky/\(run.uuidString)") }
    private func runFile(_ id: UUID) -> URL { root.appendingPathComponent("runs/\(id.uuidString).json") }

    public func append(_ event: UsageEvent) throws {
        var line = try JSONEncoder().encode(event); line.append(10)
        if !FileManager.default.fileExists(atPath: usageFile.path) { try line.write(to: usageFile); return }
        let handle = try FileHandle(forWritingTo: usageFile)
        defer { try? handle.close() }
        try handle.seekToEnd()
        try handle.write(contentsOf: line)
    }
    public func loadUsage() -> [UsageEvent] {
        let data = (try? Data(contentsOf: usageFile)) ?? Data()
        return data.split(separator: 10).compactMap { try? JSONDecoder().decode(UsageEvent.self, from: $0) }
    }

    public func save(_ run: Run) throws { try JSONEncoder().encode(run).write(to: runFile(run.id), options: .atomic) }
    public func delete(_ id: UUID) throws { try FileManager.default.trashItem(at: runFile(id), resultingItemURL: nil) }
    public func loadRuns() -> [Run] {
        let files = (try? FileManager.default.contentsOfDirectory(at: root.appendingPathComponent("runs"), includingPropertiesForKeys: nil)) ?? []
        return files.compactMap { try? JSONDecoder().decode(Run.self, from: Data(contentsOf: $0)) }
            .map(Self.closeInterrupted).sorted { $0.createdAt > $1.createdAt }
    }
    /// A run still marked as running was cut off when the app quit.
    static func closeInterrupted(_ run: Run) -> Run {
        guard run.state == .running else { return run }
        var run = run
        run.state = .cancelled
        for i in run.steps.indices where run.steps[i].state == .running || run.steps[i].state == .waiting { run.steps[i].state = .cancelled }
        return run
    }

    private var promptsFile: URL { root.appendingPathComponent("prompts.json") }
    public func loadPrompts() -> [SavedPrompt] {
        (try? JSONDecoder().decode([SavedPrompt].self, from: Data(contentsOf: promptsFile))) ?? []
    }
    public func save(_ prompts: [SavedPrompt]) throws { try JSONEncoder().encode(prompts).write(to: promptsFile, options: .atomic) }

    public func loadSettings() -> Settings {
        var settings = (try? JSONDecoder().decode(Settings.self, from: Data(contentsOf: settingsFile))) ?? Settings()
        settings.migrate()
        return settings
    }
    public func save(_ settings: Settings) throws { try JSONEncoder().encode(settings).write(to: settingsFile, options: .atomic) }
}

public func lastUse(_ events: [UsageEvent]) -> [ModelRef: Date] {
    events.reduce(into: [:]) { $0[$1.model] = max($0[$1.model] ?? .distantPast, $1.date) }
}

public struct ModelTotal: Identifiable, Sendable, Equatable {
    public var model: ModelRef
    public var usage: TokenUsage
    public var id: String { model.id }
}

/// Every model the app can use, in a fixed order so rows do not jump, followed by used ones no longer offered.
public func modelRows(_ available: [ModelRef], _ used: [ModelTotal]) -> [ModelTotal] {
    var rest = used
    let rows = available.flatMap { ref -> [ModelTotal] in
        let mine = rest.filter { ref.covers($0.model) }
        rest.removeAll { mine.contains($0) }
        return mine.isEmpty ? [ModelTotal(model: ref, usage: .init())] : mine
    }
    return rows + rest
}

public func totals(_ events: [UsageEvent], _ period: UsagePeriod, now: Date = Date(), calendar: Calendar = .current) -> [ModelTotal] {
    let granularity: Calendar.Component = period == .day ? .day : .month
    var sums: [ModelRef: TokenUsage] = [:]
    for e in events where calendar.isDate(e.date, equalTo: now, toGranularity: granularity) { sums[e.model, default: .init()] = sums[e.model, default: .init()] + e.usage }
    return sums.map { ModelTotal(model: $0.key, usage: $0.value) }.sorted { ($0.usage.total, $1.id) > ($1.usage.total, $0.id) }
}
