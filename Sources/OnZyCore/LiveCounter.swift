import Foundation

/// Called while a model works. Numbers are estimates until the service sends an exact count.
public typealias LiveUsage = @Sendable (ModelRef, TokenUsage) -> Void

/// Keeps a running token count for one model call: exact counts where the service sends them,
/// an estimate from the streamed text in between.
final class LiveCounter: @unchecked Sendable {
    private let lock = NSLock()
    private let report: LiveUsage
    private var model: ModelRef
    private var exact = TokenUsage()
    private var estimate = 0.0
    private var lastReport = Date.distantPast

    init(_ model: ModelRef, _ report: @escaping LiveUsage) { self.model = model; self.report = report }

    /// Czech runs near 2 bytes per token, English near 4; 3 rarely overshoots.
    func text(_ s: String) { add(Double(s.utf8.count) / 3) }
    func tokens(_ n: Double) { add(n) }
    private func add(_ n: Double) {
        lock.lock(); defer { lock.unlock() }
        estimate += n
        if Date().timeIntervalSince(lastReport) > 0.1 { send() }
    }
    /// An exact total replaces everything estimated so far.
    func set(_ usage: TokenUsage, model: ModelRef? = nil) {
        lock.lock(); defer { lock.unlock() }
        if let model { self.model = model }
        exact = usage; estimate = 0
        send()
    }
    private func send() {
        lastReport = Date()
        report(model, exact + TokenUsage(output: Int(estimate)))
    }
}
