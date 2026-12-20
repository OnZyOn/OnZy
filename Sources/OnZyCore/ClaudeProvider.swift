import Foundation

/// Talks to the official, unmodified `claude` binary under the user's own subscription login.
public struct ClaudeProvider: Provider {
    public let id = ProviderID.claude
    var effort: Effort?
    public init() {}

    static let isolation = ["--setting-sources", "", "--strict-mcp-config", "--no-session-persistence"]

    public func status() async -> ProviderStatus {
        guard let exe = Tools.find("claude") else { return .init(state: .notInstalled) }
        do {
            let auth = try await ProcessRunner(exe, ["auth", "status"], cwd: Tools.emptyFolder).run(input: "", timeout: 30)
            guard let info = parseJSON(auth.lines.joined(separator: "\n")), info["loggedIn"] as? Bool == true,
                  info.str("authMethod") == "claude.ai" else { return .init(state: .signedOut) }
            // "/usage" is answered locally and costs no tokens.
            let usage = try await ProcessRunner(exe, ["-p", "/usage", "--output-format", "json"] + Self.isolation, cwd: Tools.emptyFolder)
                .run(input: "", timeout: 45)
            let text = usage.lines.compactMap(parseJSON).last?.str("result") ?? ""
            return .init(state: .ready, plan: info.str("subscriptionType"), windows: Self.parseUsageText(text))
        } catch { return .init(state: .failed(error.localizedDescription)) }
    }

    public func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply {
        guard let exe = Tools.find("claude") else { throw ProviderError("Claude Code není nainstalovaný.") }
        // Agent file operations go through the local MCP server and its approval checks.
        let reasoning = effort.map { ["--effort", $0.reasoning] } ?? []
        let args = reasoning + ["-p", "--model", model, "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--system-prompt", system + untrustedDataRule,
                    "--disable-slash-commands", "--tools", folder == nil || tools != nil ? "" : "Read,Glob,Grep"] + Self.isolation + Self.toolArguments(tools)
            + (images.isEmpty ? [] : ["--input-format", "stream-json"])
        let runner = ProcessRunner(exe, args, cwd: folder ?? Tools.emptyFolder, environment: tools?.environment ?? [:])
        let stream = Stream(LiveCounter(ModelRef(.claude, model), live))
        runner.onLine = { line, _ in stream.read(line) }
        let out = try await runner.run(input: images.isEmpty ? prompt : try Self.message(prompt, images), timeout: 1200)
        try Task.checkCancellation()
        return try Self.parseReply(out.lines, stderr: out.stderr)
    }

    static func message(_ prompt: String, _ images: [URL]) throws -> String {
        let pictures = try images.map { ["type": "image", "source": ["type": "base64", "media_type": "image/jpeg", "data": try Data(contentsOf: $0).base64EncodedString()]] as JSON }
        let message: JSON = ["type": "user", "message": ["role": "user", "content": pictures + [["type": "text", "text": prompt]]] as JSON]
        return String(decoding: try JSONSerialization.data(withJSONObject: message), as: UTF8.self) + "\n"
    }

    static func toolArguments(_ tools: ToolAccess?) -> [String] {
        guard let tools else { return [] }
        let config = #"{"mcpServers":{"onzy":{"type":"http","url":"\#(tools.url)","headers":{"Authorization":"Bearer ${\#(ToolAccess.variable)}"}}}}"#
        return ["--mcp-config", config, "--allowedTools", "mcp__onzy"]
    }

    /// Follows the event stream; one call may contain several messages when the model reads files.
    final class Stream: @unchecked Sendable {
        private let counter: LiveCounter
        private var finished = TokenUsage(), current = TokenUsage()
        init(_ counter: LiveCounter) { self.counter = counter }

        func read(_ line: String) {
            guard let json = parseJSON(line) else { return }
            if json.str("type") == "system", json.str("subtype") == "thinking_tokens" {
                counter.tokens(json.num("estimated_tokens_delta") ?? 0)
            }
            guard json.str("type") == "stream_event", let event = json.obj("event") else { return }
            switch event.str("type") {
            case "message_start":
                guard let message = event.obj("message") else { return }
                finished = finished + current
                current = Self.usage(message.obj("usage") ?? [:])
                counter.set(finished + current, model: message.str("model").map { ModelRef(.claude, $0) })
            case "content_block_delta":
                if let text = event.obj("delta")?.str("text") { counter.text(text) }
            case "message_delta":
                if let usage = event.obj("usage") { current = Self.usage(usage); counter.set(finished + current) }
            default: break
            }
        }
        static func usage(_ u: JSON) -> TokenUsage {
            let cached = u.int("cache_read_input_tokens")
            return TokenUsage(input: u.int("input_tokens") + u.int("cache_creation_input_tokens") + cached, cached: cached, output: u.int("output_tokens"))
        }
    }

    static func parseReply(_ lines: [String], stderr: String) throws -> ModelReply {
        var windows: [LimitWindow] = [], usage: [ModelRef: TokenUsage] = [:], final: JSON?
        for event in lines.compactMap(parseJSON) {
            switch event.str("type") {
            case "rate_limit_event": windows = event.obj("rate_limit_info").map(parseWindows) ?? windows
            case "result": final = event
            default: break
            }
        }
        for (name, value) in final?.obj("modelUsage") ?? [:] {
            guard let u = value as? JSON else { continue }
            let cached = u.int("cacheReadInputTokens")
            usage[ModelRef(.claude, u.str("canonicalModel") ?? name)] = TokenUsage(
                input: u.int("inputTokens") + u.int("cacheCreationInputTokens") + cached, cached: cached, output: u.int("outputTokens"))
        }
        let text = final?.str("result") ?? ""
        guard let final, final["is_error"] as? Bool != true, !text.isEmpty else {
            let reason = [text, stderr.trimmingCharacters(in: .whitespacesAndNewlines)].first { !$0.isEmpty }
            throw ProviderError(reason ?? "Claude nevrátil žádnou odpověď.", usage: usage, windows: windows)
        }
        return ModelReply(text: text, usage: usage, windows: windows)
    }

    static func parseWindows(_ info: JSON) -> [LimitWindow] {
        let names = ["five_hour": ("5h", "5 hodin"), "seven_day": ("7d", "Týden")]
        return (info.obj("unifiedWindows") ?? [:]).compactMap { key, value in
            guard let w = value as? JSON, let used = w.num("utilization") else { return nil }
            let family = key.hasPrefix("seven_day_") ? String(key.dropFirst(10)) : nil
            let (id, title) = names[key] ?? (family.map { ("7d-\($0)", "Týden, \($0.capitalized)") } ?? (key, key))
            return LimitWindow(id: id, title: title, usedPercent: used * 100,
                               resetsAt: w.num("resetsAt").map(Date.init(timeIntervalSince1970:)), modelFamily: family)
        }.sorted { $0.id < $1.id }
    }

    /// Parses lines such as "Current week (all models): 57% used · day 4 of 7 · resets Dec 23 at 7am (Europe/Prague)".
    static func parseUsageText(_ text: String, now: Date = Date()) -> [LimitWindow] {
        let line = #/^Current (session|week)(?: \(([^)]+)\))?: (\d+(?:\.\d+)?)% used(.*)$/#
        return text.split(separator: "\n").compactMap { row in
            guard let m = try? line.wholeMatch(in: row) else { return nil }
            let reset = parseReset(String(m.4), now: now)
            let percent = Double(m.3) ?? 0
            if m.1 == "session" { return LimitWindow(id: "5h", title: "5 hodin", usedPercent: percent, resetsAt: reset) }
            guard let scope = m.2.map(String.init), scope != "all models" else {
                return LimitWindow(id: "7d", title: "Týden", usedPercent: percent, resetsAt: reset)
            }
            let family = scope.lowercased().replacingOccurrences(of: " only", with: "")
            return LimitWindow(id: "7d-\(family)", title: "Týden, \(family.capitalized)", usedPercent: percent, resetsAt: reset, modelFamily: family)
        }
    }

    static func parseReset(_ text: String, now: Date) -> Date? {
        let pattern = #/resets (?:([A-Z][a-z]{2}) (\d{1,2}) at )?(\d{1,2})(?::(\d{2}))?(am|pm) \(([^)]+)\)/#
        guard let m = try? pattern.firstMatch(in: text), let zone = TimeZone(identifier: String(m.6)) else { return nil }
        var calendar = Calendar(identifier: .gregorian); calendar.timeZone = zone
        var parts = calendar.dateComponents([.year, .month, .day], from: now)
        let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        let hasDate = m.1 != nil
        if let month = m.1, let day = m.2 {
            guard let i = months.firstIndex(of: String(month)) else { return nil }
            parts.month = i + 1; parts.day = Int(day)
        }
        parts.hour = (Int(m.3) ?? 0) % 12 + (m.5 == "pm" ? 12 : 0)
        parts.minute = m.4.flatMap { Int($0) } ?? 0
        guard let date = calendar.date(from: parts) else { return nil }
        // No year (or no day) in the text: a moment clearly in the past means the next one.
        if date < now.addingTimeInterval(-3600) {
            return hasDate ? (date < now.addingTimeInterval(-30 * 86400) ? calendar.date(byAdding: .year, value: 1, to: date) : date)
                           : calendar.date(byAdding: .day, value: 1, to: date)
        }
        return date
    }
}
