import Foundation

public enum ProviderID: String, Codable, CaseIterable, Sendable, Identifiable {
    case claude, chatgpt, gemini, copilot, local
    public var id: String { rawValue }
    public var name: String {
        switch self {
        case .claude: "Claude"
        case .chatgpt: "ChatGPT"
        case .gemini: "Gemini"
        case .copilot: "Copilot"
        case .local: "V Macu"
        }
    }
    public static let subscriptions: [ProviderID] = [.claude, .chatgpt]
    /// Cost nothing and work with text only.
    public static let free: [ProviderID] = [.gemini, .copilot, .local]
    public var isFree: Bool { Self.free.contains(self) }
}

public struct ModelRef: Codable, Hashable, Sendable, Identifiable {
    public var provider: ProviderID
    public var model: String
    public init(_ provider: ProviderID, _ model: String) { self.provider = provider; self.model = model }
    public var id: String { "\(provider.rawValue)/\(model)" }

    /// Claude is called by a short name ("opus") but reports the full one ("claude-opus-5-5").
    public func covers(_ used: ModelRef) -> Bool {
        used.provider == provider && (used.model == model || provider == .claude && used.model.split(separator: "-").contains(Substring(model)))
    }

    /// The name without version numbers: "gpt-6.2-sol" and "gpt-7-sol" are the same line of models.
    var line: String { model.split(separator: "-").filter { $0.first?.isNumber != true }.joined(separator: "-") }

    /// "claude-opus-5-5" -> "Opus 5.5", "opus" -> "Opus", "gpt-6.2-sol" -> "GPT-6.2 Sol"
    public var label: String {
        if provider == .copilot { return provider.name }
        if provider == .local { return model.replacingOccurrences(of: ":latest", with: "").replacingOccurrences(of: ":", with: " ") }
        if provider == .gemini {
            return model.split(separator: "-").filter { !["low", "medium", "high", "xhigh"].contains($0) }.map(\.capitalized).joined(separator: " ")
        }
        var parts = model.split(separator: "-").map(String.init)
        if parts.first == "claude" { parts.removeFirst() }
        if parts.first == "gpt", parts.count > 1 {
            return (["GPT-" + parts[1]] + parts.dropFirst(2).map(\.capitalized)).joined(separator: " ")
        }
        let words = parts.filter { Int($0) == nil }.map(\.capitalized)
        let numbers = parts.filter { Int($0) != nil && $0.count < 5 }
        return (words + (numbers.isEmpty ? [] : [numbers.joined(separator: ".")])).joined(separator: " ")
    }
}

/// What a piece of work needs. The planner assigns it, the router maps it to a model.
public enum Role: String, Codable, CaseIterable, Sendable, Identifiable {
    case planning, photos, lookup, quick, writing, coding, analysis, review
    public var id: String { rawValue }
    /// Roles a model can be chosen for; looking things up needs none.
    public static let settable = allCases.filter { $0 != .lookup }
    public static let work: [Role] = [.quick, .writing, .coding, .analysis]
    public var name: String {
        switch self {
        case .planning: "Plánování"
        case .photos: "Fotky"
        case .lookup: "Vyhledávání"
        case .quick: "Rychlá práce"
        case .writing: "Psaní"
        case .coding: "Kód"
        case .analysis: "Analýza"
        case .review: "Závěrečná kontrola"
        }
    }
}

public struct TokenUsage: Codable, Hashable, Sendable {
    /// All input tokens, including the ones served from cache.
    public var input: Int
    public var cached: Int
    public var output: Int
    public init(input: Int = 0, cached: Int = 0, output: Int = 0) {
        self.input = input; self.cached = cached; self.output = output
    }
    public var total: Int { input + output }
    public static func + (a: Self, b: Self) -> Self {
        .init(input: a.input + b.input, cached: a.cached + b.cached, output: a.output + b.output)
    }
}

/// One limit window exactly as the provider reports it (5 hours, a week, ...).
public struct LimitWindow: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var title: String
    public var usedPercent: Double
    public var resetsAt: Date?
    /// Set when the limit only concerns one model family, e.g. "opus".
    public var modelFamily: String?
    public init(id: String, title: String, usedPercent: Double, resetsAt: Date? = nil, modelFamily: String? = nil) {
        self.id = id; self.title = title; self.usedPercent = usedPercent
        self.resetsAt = resetsAt; self.modelFamily = modelFamily
    }
}

public struct ProviderStatus: Sendable, Equatable {
    public enum State: Sendable, Equatable { case checking, notInstalled, signedOut, ready, failed(String) }
    public var heldWindows: [String:LimitWindow] = [:]
    public var state: State
    public var plan: String?
    public var windows: [LimitWindow]
    /// Nil when the provider does not list its models.
    public var models: [String]?
    public init(state: State, plan: String? = nil, windows: [LimitWindow] = [], models: [String]? = nil) {
        self.state = state; self.plan = plan; self.windows = windows; self.models = models
    }
}

public struct ModelReply: Sendable {
    public var text: String
    public var usage: [ModelRef: TokenUsage]
    /// Fresh limits, when the provider sends them together with the answer.
    public var windows: [LimitWindow]
    public init(text: String, usage: [ModelRef: TokenUsage], windows: [LimitWindow] = []) {
        self.text = text; self.usage = usage; self.windows = windows
    }
}

public struct ProviderError: LocalizedError, Sendable {
    public var message: String
    /// Tokens burned by the failed attempt still count.
    public var usage: [ModelRef: TokenUsage]
    public var windows: [LimitWindow]
    public init(_ message: String, usage: [ModelRef: TokenUsage] = [:], windows: [LimitWindow] = []) {
        self.message = message; self.usage = usage; self.windows = windows
    }
    public var errorDescription: String? { message }
}

public protocol Provider: Sendable {
    var id: ProviderID { get }
    func status() async -> ProviderStatus
    func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply
}

public struct Step: Codable, Identifiable, Sendable, Equatable {
    public enum State: String, Codable, Sendable { case waiting, running, done, failed, cancelled }
    public var id = UUID()
    public var role: Role
    public var title: String
    public var instructions: String
    /// Zero-based indexes among the work steps.
    public var dependsOn: [Int]
    public var state: State = .waiting
    public var model: ModelRef?
    /// Too demanding for a free model. Optional, so older runs still load.
    public var hard: Bool?
    /// Set when the step must run on exactly this model.
    public var pinned: ModelRef?
    public var output = ""
    public var usage = TokenUsage()
    /// Why a model was skipped or replaced, in order.
    public var notes: [String] = []
    public init(role: Role, title: String, instructions: String = "", dependsOn: [Int] = []) {
        self.role = role; self.title = title; self.instructions = instructions; self.dependsOn = dependsOn
    }
}

public struct Run: Codable, Identifiable, Sendable, Equatable {
    public enum State: String, Codable, Sendable { case running, done, failed, cancelled }
    public var id = UUID()
    public var createdAt = Date()
    public var task: String
    public var folder: URL?
    /// Other folders the agent may work in.
    public var moreFolders: [URL]?
    public var folders: [URL] { (folder.map { [$0] } ?? []) + (moreFolders ?? []) }
    /// OnZy's copies of the attached photos.
    public var photos: [URL]?
    /// Photos from earlier in the conversation; the models may look at them again.
    public var earlierPhotos: [URL]?
    /// What was found in the photos, as text.
    public var photoNotes: String?
    /// First run of the conversation; nil when this run started it.
    public var thread: UUID?
    /// Earlier messages and answers the models should know about.
    public var context: String?
    /// Other tasks this one may know about (the same folder).
    public var related: String?
    public var skill: Skill?
    /// Files proposed by Domain Modeling, including older ones nobody saved yet.
    public var drafts: [Draft]?
    /// The interview has nothing left to ask.
    public var finished: Bool?
    /// Graphify's map as a web page.
    public var map: URL?
    /// What Playwright photographed.
    public var shots: [URL]?
    public var wholeMac: Bool?
    public var automaticWorkspace: Bool?
    public var browserTask: Bool?
    /// Nobody may be at the Mac, so anything that needs a yes is refused.
    public var fromPhone: Bool?
    public mutating func isolateBrowser(_ enabled: Bool, prior: [Run]) {
        browserTask = enabled
        let compatible = prior.filter { ($0.browserTask == true || $0.skill == .playwright) == enabled }
        context = Self.context(from: compatible)
        earlierPhotos = compatible.last { $0.photos != nil }?.photos
    }
    public var changes: [String]?
    public var restored: Bool?
    public var state: State = .running
    public var steps: [Step] = []
    public var result = ""
    public var reviewNotes = ""
    public var error: String?
    public init(task: String, folder: URL? = nil, photos: [URL] = [], skill: Skill? = nil, following previous: [Run] = []) {
        self.task = task; self.folder = folder; self.skill = skill
        if skill == .domainModeling, let known = previous.last(where: { $0.drafts != nil })?.drafts { drafts = Draft.pending(known, in: folder) }
        self.photos = photos.isEmpty ? nil : photos
        earlierPhotos = previous.last { $0.photos != nil }?.photos
        guard let first = previous.first else { return }
        thread = first.threadID
        context = Self.context(from: previous)
    }
    public var threadID: UUID { thread ?? id }

    /// The latest exchanges, oldest first. Capped, so a long conversation does not eat the limits.
    public static func context(from runs: [Run], limit: Int = 24_000) -> String? {
        var parts: [String] = [], room = limit
        for run in runs.reversed() where !run.result.isEmpty {
            let photos = run.photoNotes.map { "\n<fotky>\n\($0)\n</fotky>" } ?? ""
            let part = "<uzivatel>\n\(run.task)\(photos)\n</uzivatel>\n<odpoved>\n\(run.result)\n</odpoved>"
            if part.count > room {
                if parts.isEmpty { parts.append(String(part.prefix(limit)) + "\n[zkráceno]") }
                break
            }
            parts.append(part); room -= part.count
        }
        return parts.isEmpty ? nil : parts.reversed().joined(separator: "\n")
    }
    public var usage: TokenUsage { steps.reduce(TokenUsage()) { $0 + $1.usage } }
}

public enum AIProfile: String, Codable, CaseIterable, Sendable {
    case custom = "Vlastní", quality = "Kvalita", economy = "Úsporný"
}
public struct Settings: Codable, Sendable, Equatable {
    /// Per role: first choice, then backups.
    public var routing: [String: [ModelRef]]
    /// A provider is left alone once one of its limits reaches this percentage.
    public var limitThreshold: Double
    /// Free services the user switched off. Optional, so older settings still load.
    public var off: [ProviderID]?
    /// Look programming questions up on Stack Overflow. Optional, so older settings still load.
    public var stackOverflow: Bool?
    public var searchesStackOverflow: Bool { stackOverflow ?? true }
    /// The whip crack when a message is sent. Optional, so older settings still load.
    public var whip: Bool?
    public var cracksWhip: Bool { whip ?? true }
    /// Take turns among all models, the free ones first. Optional, so older settings still load.
    public var effort: Effort?
    public var confirmEveryTool: Bool?
    public var connectors: Set<Connector>?
    public var mcpURL: String?
    public var priority: ProviderID?
    public var profile: AIProfile?
    public var preferChatGPT: Bool?
    public var spread: Bool?
    public var spreads: Bool { spread ?? true }
    /// Tasks know about tasks in other folders too. Optional, so older settings still load.
    public var acrossFolders: Bool?
    public var sharesFolders: Bool { acrossFolders ?? false }
    public func isOff(_ id: ProviderID) -> Bool { off?.contains(id) ?? false }
    public init(routing: [String: [ModelRef]] = Self.defaultRouting, limitThreshold: Double = 90) {
        self.routing = routing; self.limitThreshold = limitThreshold
    }
    /// Fable is left out on purpose: on a subscription it can be billed separately as usage credits.
    public static let claudeModels = ["opus", "sonnet", "haiku"]
    public static let chatgptModels = ["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6-luna"]
    static let gemini = ModelRef(.gemini, "gemini-4-hydrogen-medium"), helium = ModelRef(.gemini, "gemini-helium-medium")
    static let lastResort = [ModelRef(.copilot, "auto"), ModelRef(.local, "gpt-oss:20b")]
    private static func pool(_ claude: [String], _ chatgpt: [String], chatgptFirst: Bool = false) -> [ModelRef] {
        let a = claude.map { ModelRef(.claude, $0) }, b = chatgpt.map { ModelRef(.chatgpt, $0) }
        return chatgptFirst ? b.prefix(1) + a + b.dropFirst() : a + b
    }
    /// Who is good enough for what. With `spread` they take turns, otherwise the order decides.
    public static let defaultRouting: [String: [ModelRef]] = [
        Role.planning.rawValue: pool(["sonnet"], ["gpt-6.2-sol"]) + [gemini] + lastResort,
        Role.photos.rawValue: pool(["haiku"], ["gpt-6-luna"]),
        Role.quick.rawValue: [gemini] + pool(["haiku"], ["gpt-6-luna"]) + lastResort,
        Role.writing.rawValue: pool(["sonnet"], ["gpt-6.2-sol", "gpt-6.1-terra"]) + [helium, gemini] + lastResort,
        Role.coding.rawValue: pool(["sonnet"], ["gpt-6.2-sol"], chatgptFirst: true) + [helium, gemini] + lastResort,
        Role.analysis.rawValue: pool(["opus"], ["gpt-6.3-astra"], chatgptFirst: true) + [helium, gemini] + lastResort,
        Role.review.rawValue: pool(["opus"], ["gpt-6.3-astra"]) + [helium, gemini] + lastResort,
    ]
    /// Every model of a service that OnZy can use now.
    public func available(_ id: ProviderID, _ status: ProviderStatus?) -> [ModelRef] {
        let usual = switch id { case .claude: Self.claudeModels; case .chatgpt: Self.chatgptModels; default: [String]() }
        return isOff(id) ? [] : (status?.models ?? usual).map { ModelRef(id, $0) }
    }
    public func models(for role: Role) -> [ModelRef] { routing[role.rawValue] ?? Self.defaultRouting[role.rawValue] ?? [] }
}
