import Foundation

/// The free services only ever get text: no folder, no browser, no pictures. The router keeps such steps away from them.
private func joined(_ system: String, _ prompt: String) -> String { "<pokyny>\n\(system)\(untrustedDataRule)\nNepoužívej žádné nástroje, odpověz rovnou.\n</pokyny>\n\n\(prompt)" }

/// Gemini through Google's unmodified Antigravity CLI and the user's Google login. Google's terms allow calling it headless from another app.
public struct GeminiProvider: Provider {
    var effort: Effort?
    public let id = ProviderID.gemini
    public init() {}

    static let deny = #"{"agentMode":"","toolPermission":"request-review","useG1Credits":false,"permissions":{"deny":["read_file(*)","write_file(*)","read_url(*)","execute_url(*)","command(*)","mcp(*)"]}}"#

    public func status() async -> ProviderStatus {
        guard let exe = Tools.find("agy") else { return .init(state: .notInstalled) }
        do {
            let login = try await ProcessRunner(exe, ["login", "--status"], cwd: Tools.emptyFolder).run(input: "", timeout: 30)
            guard login.status == 0 else { return .init(state: .signedOut) }
            async let list = ProcessRunner(exe, ["models"], cwd: Tools.emptyFolder).run(input: "", timeout: 45)
            // Answered without a model, so it costs nothing.
            async let quota = try? ProcessRunner(exe, ["usage", "--json"], cwd: Tools.emptyFolder).run(input: "", timeout: 45)
            let models = Self.parseModels(try await list.lines), windows = Self.parseUsage(await quota?.lines ?? [])
            return models.isEmpty ? .init(state: .failed("Antigravity nevypsalo žádný bezplatný model.")) : .init(state: .ready, windows: windows, models: models)
        } catch { return .init(state: .failed(error.localizedDescription)) }
    }

    static func parseUsage(_ lines: [String]) -> [LimitWindow] {
        let groups = lines.compactMap(parseJSON).last?.obj("command")?.obj("data")?["groups"] as? [JSON] ?? []
        return groups.filter { $0.str("name")?.contains("Gemini") == true }.flatMap { $0["buckets"] as? [JSON] ?? [] }.compactMap { bucket in
            guard let left = bucket.num("remaining_fraction") else { return nil }
            let window = bucket.str("window") ?? ""
            return LimitWindow(id: bucket.str("id") ?? window, title: window == "weekly" ? "Týden" : window == "5h" ? "5 hodin" : window, usedPercent: (1 - left) * 100,
                               resetsAt: bucket.str("reset_time").flatMap { (try? Date($0, strategy: .iso8601)) ?? (try? Date($0, strategy: .iso8601.time(includingFractionalSeconds: true))) })
        }
    }

    /// The free plan covers Helium and Hydrogen; one effort of each is enough.
    static func parseModels(_ lines: [String]) -> [String] {
        let slugs = lines.compactMap { $0.split(whereSeparator: \.isWhitespace).first.map(String.init) }
        return slugs.filter { $0.hasPrefix("gemini-") && $0.hasSuffix("-medium") && ($0.contains("helium") || $0.contains("hydrogen")) }
    }

    public func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply {
        guard let exe = Tools.find("agy") else { throw ProviderError("Antigravity není nainstalované.") }
        let chosen = model.hasSuffix("-medium") && effort != nil ? String(model.dropLast(6)) + effort!.reasoning : model
        let runner = ProcessRunner(exe, ["--model", chosen, "--input-format", "stream-json", "--output-format", "stream-json", "--sandbox",
                                         "--disable-slash-commands", "--settings", Self.deny], cwd: Tools.emptyFolder)
        let counter = LiveCounter(ModelRef(.gemini, model), live)
        runner.onLine = { line, _ in
            if let text = parseJSON(line)?.obj("step_update")?.str("text_delta") { counter.text(text) }
        }
        let message: JSON = ["event": "user", "message": ["content": joined(system, prompt)]]
        let input = String(decoding: try JSONSerialization.data(withJSONObject: message), as: UTF8.self) + "\n"
        let out = try await runner.run(input: input, timeout: 600)
        try Task.checkCancellation()
        return try Self.parseReply(out.lines, stderr: out.stderr, model: model)
    }

    static func parseReply(_ lines: [String], stderr: String, model: String) throws -> ModelReply {
        let result = lines.compactMap(parseJSON).last { $0.str("event") == "result" }?.obj("result")
        let u = result?.obj("usage") ?? [:]
        let spent = TokenUsage(input: u.int("input_tokens"), cached: u.int("cache_read_tokens"), output: u.int("output_tokens"))
        let usage = spent.total > 0 ? [ModelRef(.gemini, model): spent] : [:]
        let text = (result?.str("response") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard result?.str("status") == "SUCCESS", !text.isEmpty else {
            let reason = [result?.str("error") ?? "", stderr.trimmingCharacters(in: .whitespacesAndNewlines)].first { !$0.isEmpty }
            throw ProviderError(reason.map { String($0.suffix(300)) } ?? "Gemini nevrátil žádnou odpověď.", usage: usage)
        }
        return ModelReply(text: text, usage: usage)
    }
}

/// GitHub's unmodified Copilot CLI. On the free plan the service picks the model itself.
public struct CopilotProvider: Provider {
    public let id = ProviderID.copilot
    public init() {}

    var effort: Effort?
    static let model = "auto"
    /// Kept apart from the user's own Copilot, so its hooks, plugins and servers do not run here.
    static var home: URL { Storage.root.appendingPathComponent("copilot") }
    static var environment: [String: String] { ["COPILOT_HOME": home.path, "COPILOT_AUTO_UPDATE": "false"] }

    public func status() async -> ProviderStatus {
        guard Tools.find("copilot") != nil else { return .init(state: .notInstalled) }
        let config = (try? String(contentsOf: Self.home.appendingPathComponent("config.json"), encoding: .utf8)) ?? ""
        guard Self.signedIn(config) else { return .init(state: .signedOut) }
        // GitHub's refusal is remembered for a while, so the rotation does not try Copilot with every task.
        if let refused = try? FileManager.default.attributesOfItem(atPath: Self.refusal.path)[.modificationDate] as? Date, Date().timeIntervalSince(refused) < 6 * 3600 {
            return .init(state: .failed(Self.notAllowed))
        }
        return .init(state: .ready, models: [Self.model])
    }
    static let notAllowed = "GitHub Copilot není pro tento účet povolený. Zapnete ho na github.com/settings/copilot."
    static var refusal: URL { home.appendingPathComponent("onzy-refused") }
    static func signedIn(_ config: String) -> Bool { config.contains(#/"login"\s*:\s*"[^"]+"/#) }

    public func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply {
        guard let exe = Tools.find("copilot") else { throw ProviderError("GitHub Copilot není nainstalovaný.") }
        let reasoning = effort.map { ["--reasoning-effort", $0.reasoning] } ?? []
        let runner = ProcessRunner(exe, reasoning + ["--model", model, "--output-format", "json", "--stream", "on", "--no-ask-user", "--available-tools=",
                                         "--deny-tool=shell", "--deny-tool=write", "--deny-tool=url", "--disable-builtin-mcps", "--no-custom-instructions", "--no-auto-update"],
                                   cwd: Tools.emptyFolder, environment: Self.environment)
        let counter = LiveCounter(ModelRef(.copilot, model), live)
        runner.onLine = { line, _ in
            if let json = parseJSON(line), json.str("type") == "assistant.message_delta", let text = json.obj("data")?.str("deltaContent") { counter.text(text) }
        }
        let out = try await runner.run(input: joined(system, prompt), timeout: 600)
        // Copilot keeps a log of every session; the conversation already lives in OnZy.
        try? FileManager.default.removeItem(at: Self.home.appendingPathComponent("session-state"))
        try Task.checkCancellation()
        do {
            let reply = try Self.parseReply(out.lines, stderr: out.stderr, model: model)
            try? FileManager.default.removeItem(at: Self.refusal)
            return reply
        } catch let error as ProviderError where error.message == Self.notAllowed {
            FileManager.default.createFile(atPath: Self.refusal.path, contents: Data())
            throw error
        }
    }

    /// Only explicit account windows count. Never derive them from token totals or monthly credits.
    static func windows(_ data: JSON) -> [LimitWindow] {
        let limits = data.obj("rateLimits") ?? data.obj("rate_limits") ?? [:]
        return limits.compactMap { key, raw in
            guard let w = raw as? JSON, let percent = w.num("usedPercent") ?? w.num("used_percent"),
                  percent.isFinite, (0...100).contains(percent) else { return nil }
            let minutes = w.int("windowDurationMins")
            let week = minutes == 10080 || key.lowercased() == "weekly"
            guard week || minutes == 300 || key == "5h" else { return nil }
            let date = w.num("resetsAt").map(Date.init(timeIntervalSince1970:)) ?? w.str("resetsAt").flatMap { try? Date($0,strategy:.iso8601) }
            return LimitWindow(id:week ? "7d" : "5h",title:week ? "Týden" : "5 hodin",usedPercent:percent,resetsAt:date)
        }
    }

    static func parseReply(_ lines: [String], stderr: String, model: String) throws -> ModelReply {
        var quotas: [String:LimitWindow] = [:]
        var text = "", problem = "", spent = TokenUsage(), written = 0
        for event in lines.compactMap(parseJSON) {
            let data = event.obj("data") ?? [:]
            if ["assistant.usage","session.usage_info","session.rate_limits"].contains(event.str("type") ?? "") {
                for window in windows(data) { quotas[window.id] = window }
            }
            switch event.str("type") {
            case "assistant.message":
                if let content = data.str("content"), !content.isEmpty { text = content }
                written += data.int("outputTokens")
            case "assistant.usage":
                spent = spent + TokenUsage(input: data.int("inputTokens"), cached: data.int("cacheReadTokens"), output: data.int("outputTokens"))
            case "session.error": problem = data.str("message") ?? problem
            default: break
            }
        }
        if spent.total == 0 { spent.output = written }
        let usage = spent.total > 0 ? [ModelRef(.copilot, model): spent] : [:]
        text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard problem.isEmpty, !text.isEmpty else {
            var reason = [problem, stderr.trimmingCharacters(in: .whitespacesAndNewlines)].first { !$0.isEmpty }
            if reason?.contains("Access denied by policy") == true { reason = notAllowed }
            throw ProviderError(reason.map { String($0.prefix(300)) } ?? "Copilot nevrátil žádnou odpověď.", usage: usage, windows:Array(quotas.values))
        }
        return ModelReply(text: text, usage: usage, windows:Array(quotas.values))
    }
}

/// Models downloaded in Ollama. They run on this Mac, so nothing leaves it and there is no limit.
public struct LocalProvider: Provider {
    public let id = ProviderID.local
    public init() {}

    /// Small models lose a bracket now and then; Ollama can hold them to the shape of the plan.
    static var planFormat: JSON {
        let step: JSON = ["type": "object", "required": ["title", "kind", "instructions", "hard", "dependsOn"], "properties": [
            "title": ["type": "string"], "kind": ["type": "string", "enum": Role.work.map(\.rawValue)], "instructions": ["type": "string"],
            "hard": ["type": "boolean"], "dependsOn": ["type": "array", "items": ["type": "integer"]]] as JSON]
        return ["type": "object", "required": ["steps"], "properties": ["look": ["type": "boolean"], "search": ["type": "string"], "steps": ["type": "array", "items": step] as JSON] as JSON]
    }

    static let server = URL(string: "http://127.0.0.1:11434")!

    public func status() async -> ProviderStatus {
        guard Tools.find("ollama") != nil else { return .init(state: .notInstalled) }
        var data = await Self.list()
        if data == nil {
            // In the background and without a window.
            _ = try? await ProcessRunner(URL(fileURLWithPath: "/usr/bin/open"), ["-gj", "-a", "Ollama"]).run(input: "", timeout: 10)
            for _ in 0..<40 where data == nil {
                try? await Task.sleep(for: .milliseconds(250))
                data = await Self.list()
            }
        }
        guard let data else { return .init(state: .failed("Ollama neběží.")) }
        let models = Self.parseModels(data)
        return models.isEmpty ? .init(state: .failed("V Ollamě není stažený žádný model.")) : .init(state: .ready, models: models)
    }
    private static func list() async -> Data? {
        var request = URLRequest(url: server.appendingPathComponent("api/tags")); request.timeoutInterval = 3
        return try? await URLSession.shared.data(for: request).0
    }
    /// Only models that answer and are really stored here: Ollama also lists cloud ones, which are billed.
    static func parseModels(_ data: Data) -> [String] {
        let models = parseJSON(String(decoding: data, as: UTF8.self))?["models"] as? [JSON] ?? []
        return models.filter { m in
            let name = m.str("name") ?? "cloud"
            return (m.str("remote_model") ?? "").isEmpty && (m.str("remote_host") ?? "").isEmpty && !name.hasSuffix("cloud")
                && (m["capabilities"] as? [String])?.contains("completion") ?? true
        }.compactMap { $0.str("name") }
    }

    public func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply {
        var body: JSON = ["model": model, "stream": true, "options": ["num_ctx": 32_768],
                          "messages": [["role": "system", "content": system + untrustedDataRule], ["role": "user", "content": prompt]]]
        if system == Prompts.planner { body["format"] = Self.planFormat }
        var request = URLRequest(url: Self.server.appendingPathComponent("api/chat"))
        request.httpMethod = "POST"; request.timeoutInterval = 600
        request.httpBody = try JSONSerialization.data(withJSONObject: body)
        let ref = ModelRef(.local, model), counter = LiveCounter(ref, live)
        var text = "", usage: [ModelRef: TokenUsage] = [:]
        let (bytes, _) = try await URLSession.shared.bytes(for: request)
        for try await line in bytes.lines {
            guard let json = parseJSON(line) else { continue }
            if let error = json.str("error") { throw ProviderError(error) }
            let message = json.obj("message")
            counter.text((message?.str("thinking") ?? "") + (message?.str("content") ?? ""))
            text += message?.str("content") ?? ""
            if json["done"] as? Bool == true { usage[ref] = TokenUsage(input: json.int("prompt_eval_count"), output: json.int("eval_count")) }
        }
        try Task.checkCancellation()
        text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { throw ProviderError("Místní model nevrátil žádnou odpověď.", usage: usage) }
        return ModelReply(text: text, usage: usage)
    }
}

public let allProviders: [ProviderID: any Provider] = [.claude: ClaudeProvider(), .chatgpt: CodexProvider(), .gemini: GeminiProvider(),
                                                       .copilot: CopilotProvider(), .local: LocalProvider()]
