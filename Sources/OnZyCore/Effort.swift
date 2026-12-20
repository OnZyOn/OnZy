import Foundation

public enum Effort: String, Codable, CaseIterable, Sendable {
    case free = "Free", medium = "Medium", high = "High"
    public var reasoning: String { self == .free ? "low" : rawValue.lowercased() }

    /// High: only the strongest paid models. Medium and Free: paid models that use fewer tokens; Free tries the free ones first.
    static let strong = ["opus", "astra", "sonnet", "sol"]
    static let thrifty = ["sonnet", "terra", "haiku", "luna"]
    /// Free reaches for a paid model only as a backup, so the cheapest one goes first.
    private var paidOrder: [String] { switch self { case .high: Self.strong; case .medium: Self.thrifty; case .free: Self.thrifty.reversed() } }

    /// Position among the paid models this effort may use; nil when it may not use the model at all.
    public func rank(_ ref: ModelRef) -> Int? {
        if ref.provider.isFree { return self == .free ? 0 : nil }
        let words = ref.model.lowercased().split(separator: "-").map(String.init)
        return paidOrder.firstIndex { words.contains($0) }
    }
    public func allows(_ ref: ModelRef) -> Bool { rank(ref) != nil }

    /// Paid models allowed at this effort, best fitting first.
    public func paid(_ models: [ModelRef]) -> [ModelRef] {
        models.filter { !$0.provider.isFree && allows($0) }.enumerated()
            .sorted { (rank($0.element)!, $0.offset) < (rank($1.element)!, $1.offset) }.map(\.element)
    }
}

public extension Settings {
    mutating func migrate() {
        if effort == nil {
            switch profile {
            case .quality: effort = .high
            case .economy: effort = .free
            default: effort = .medium
            }
        }
        if priority == nil { priority = preferChatGPT == false ? .claude : .chatgpt }
        profile = nil
        preferChatGPT = nil
        limitThreshold = 95
    }
}

public extension LimitWindow {
    var period: String? {
        if id == "5h" || title.hasPrefix("5 hodin") { return "5h" }
        if id.hasPrefix("7d") || title.hasPrefix("Týden") { return "7d" }
        return nil
    }
    func active(_ now: Date) -> Bool { (resetsAt ?? .distantFuture) > now }
}
public extension ProviderStatus {
    /// Retain the window that triggered a pause until positive evidence of recovery.
    mutating func reconcile(_ previous: ProviderStatus?, now: Date = Date()) {
        var held = previous?.heldWindows ?? [:]
        for window in windows where window.period != nil && window.modelFamily == nil {
            if window.usedPercent >= 95 && window.active(now) { held[window.id] = window }
            else if window.usedPercent < 90 || !window.active(now) { held[window.id] = nil }
        }
        heldWindows = held.filter { $0.value.active(now) }
    }
    /// When the main limits get under 10 %; nil while a reset time is unknown.
    /// - Parameter shortOnly: only the 5-hour limit counts, but a spent weekly one still has to reset, or the task could not run.
    func lowLimits(shortOnly: Bool, now: Date = Date()) -> Date? {
        let all = windows.filter { $0.period != nil && $0.modelFamily == nil }
        guard !all.isEmpty else { return nil }
        func last(_ busy: [LimitWindow]) -> Date? {
            let ends = busy.map(\.resetsAt)
            return ends.contains { $0 == nil } ? nil : ends.compactMap { $0 }.max() ?? now
        }
        let high = all.filter { $0.active(now) && $0.usedPercent >= 10 }
        guard shortOnly else { return last(high) }
        guard all.contains(where: { $0.period == "5h" }) else { return nil }
        let short = last(high.filter { $0.period == "5h" })
        let spent = last(all.filter { $0.active(now) && $0.usedPercent >= 95 } + heldWindows.values.filter { $0.active(now) })
        guard let short, let spent else { return nil }
        return max(short, spent)
    }
    func paused(_ now: Date = Date()) -> Bool {
        heldWindows.values.contains { $0.active(now) } || windows.contains {
            $0.period != nil && $0.modelFamily == nil && $0.usedPercent >= 95 && $0.active(now)
        }
    }
}
