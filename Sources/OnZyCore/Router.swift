import Foundation

public enum Router {
    public struct Choice: Equatable, Sendable { public var models: [ModelRef]; public var skipped: [String] }

    /// Usable models for a role, best first, with the reason for every skipped one.
    public static func choose(_ role: Role, settings: Settings, statuses: [ProviderID: ProviderStatus], textOnly: Bool = true, now: Date = Date()) -> Choice {
        var choice = Choice(models: [], skipped: [])
        var seen = Set<ModelRef>()
        for ref in (settings.models(for: role) + helpers(role, statuses)).map({ successor($0, statuses[$0.provider]) }) where seen.insert(ref).inserted && !settings.isOff(ref.provider) {
            if !textOnly, ref.provider.isFree {
                choice.skipped.append("\(ref.label): bezplatné modely pracují jen s textem")
            } else if let reason = obstacle(ref, settings: settings, status: statuses[ref.provider], now: now) {
                choice.skipped.append("\(ref.label): \(reason)")
            } else { choice.models.append(ref) }
        }
        return choice
    }

    /// Small models downloaded in Ollama besides the usual ones: free and private, but only good enough for simple work.
    static func helpers(_ role: Role, _ statuses: [ProviderID: ProviderStatus]) -> [ModelRef] {
        guard role == .quick, statuses[.local]?.state == .ready else { return [] }
        let usual = Set(Settings.defaultRouting.values.joined())
        return (statuses[.local]?.models ?? []).map { ModelRef(.local, $0) }.filter { !usual.contains($0) }
    }

    /// When a service replaces a model, the newest one of the same line takes over its work.
    static func successor(_ ref: ModelRef, _ status: ProviderStatus?) -> ModelRef {
        guard ref.provider == .chatgpt || ref.provider == .gemini, let models = status?.models, !models.contains(ref.model) else { return ref }
        return models.map { ModelRef(ref.provider, $0) }.first { $0.line == ref.line } ?? ref
    }

    /// Counts and plans well but makes mistakes in Czech, so texts go to it only when nobody else is left.
    static func writesPoorly(_ ref: ModelRef) -> Bool { ref.model.hasPrefix("gpt-oss") }

    /// Puts usable models in the order they should be tried. Normal work goes to a free model, hard work to a subscription one;
    /// within each group the one that has rested longest goes first. A busy model waits, so steps running together use different ones.
    static func arrange(_ models: [ModelRef], role: Role, hard: Bool, settings: Settings, busy: [ModelRef], lastUsed: [ModelRef: Date]) -> [ModelRef] {
        // The final check belongs to the best model, photos to the cheapest one that can see.
        guard settings.spreads, role == .planning || Role.work.contains(role) else { return models }
        func key(_ i: Int) -> (Int, Date, Int) {
            let ref = models[i], free = ref.provider.isFree
            // Local models share one graphics chip.
            let taken = busy.contains { $0 == ref || ref.provider == .local && $0.provider == .local }
            let poor = (role == .writing || role == .quick) && writesPoorly(ref)
            let group = (poor ? 4 : 0) + (hard ? (free ? 2 : 0) + (taken ? 1 : 0) : (free ? 0 : 1) + (taken ? 2 : 0))
            let last = lastUsed.filter { ref.covers($0.key) }.values.max() ?? .distantPast
            return (group, last, i)
        }
        return models.indices.sorted { key($0) < key($1) }.map { models[$0] }
    }

    static func obstacle(_ ref: ModelRef, settings: Settings, status: ProviderStatus?, now: Date) -> String? {
        switch status?.state {
        case .ready: break
        case .notInstalled: return "nástroj není nainstalovaný"
        case .signedOut: return "chybí přihlášení"
        case .failed(let why): return why
        case .checking, nil: return "stav ještě není známý"
        }
        if let models = status?.models, !models.contains(ref.model) { return "není k dispozici" }
        let full = status?.windows.first { w in
            w.usedPercent >= settings.limitThreshold && (w.resetsAt ?? .distantFuture) > now
                && (w.modelFamily.map { ref.model.lowercased().contains($0.lowercased()) } ?? true)
        }
        return full.map { "limit \($0.title) je na \(Int($0.usedPercent)) %" }
    }
}
