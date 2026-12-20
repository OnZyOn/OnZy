import Foundation

/// ChatGPT models through the official `codex` binary signed in with a ChatGPT plan.
public struct CodexProvider: Provider {
    public let id = ProviderID.chatgpt
    public typealias Approval = @Sendable (String) async -> Bool
    var effort: Effort?
    var access = Access.read
    var agentTools: ToolAccess?
    var external: MCPConnection?
    private var writer: ModelRef?
    private var project: URL?
    private var approval: Approval?
    public init() {}
    init(writer: ModelRef, project: URL, approval: @escaping Approval) {
        self.writer = writer
        self.project = project
        self.approval = approval
    }

    static func approvalResult(_ method: String, _ params: JSON, ask: Approval?) async -> JSON? {
        if method == "mcpServer/elicitation/request" {
            let accepted = await ask?("MCP • " + (params.str("serverName") ?? "") + "\n" + (params.str("message") ?? "")) ?? false
            return ["action":accepted ? "accept" : "decline","content":JSON()]
        }
        let permission = method == "item/permissions/requestApproval"
        guard permission || method == "item/commandExecution/requestApproval" || method == "item/fileChange/requestApproval" else { return nil }
        let denied: JSON = permission ? ["permissions": JSON()] : ["decision": "decline"]
        guard let ask else { return denied }
        guard !AgentPaths.sensitive(String(describing:params)) && !String(describing:params).lowercased().contains("keychain") else { return denied }
        let reason = params.str("reason") ?? ""
        if permission {
            guard let request = params.obj("permissions"), !request.isEmpty,
                  let data = try? JSONSerialization.data(withJSONObject: request, options: [.prettyPrinted, .withoutEscapingSlashes]),
                  await ask("Rozšíření pro tento tah\n\(reason)\n\(String(decoding: data, as: UTF8.self))") else { return denied }
            return ["permissions": request, "scope":"turn"]
        }
        let fallback = (try? JSONSerialization.data(withJSONObject:params,options:[.prettyPrinted,.withoutEscapingSlashes])).map { String(decoding:$0,as:UTF8.self) }
        let operation = params.str("command") ?? params.str("grantRoot") ?? fallback ?? ""
        guard !operation.isEmpty, !params.isEmpty, Risk.command(operation) != .blocked,
              await ask("Operace může proběhnout mimo omezení projektu a změnit další soubory.\n\(params.str("cwd") ?? "")\n\(operation)\n\(reason)") else { return denied }
        if Risk.command(operation) == .irreversible, !(await ask("Potvrďte nevratnou akci\n" + operation)) { return denied }
        return ["decision":"accept"]
    }

    static func validThread(_ result: JSON, model: String, cwd: URL, write: Bool, full: Bool = false) -> Bool {
        if full {
            return write && result.obj("sandbox")?.str("type") == "dangerFullAccess" &&
                result.str("approvalPolicy") == "on-request" && result.str("approvalsReviewer") == "user" &&
                result.str("cwd") == cwd.path && result.str("model") == model
        }
        guard let sandbox = result.obj("sandbox"), sandbox.str("type") == (write ? "workspaceWrite" : "readOnly"),
              result.str("approvalPolicy") == (write ? Access.workspace : Access.read).approvalPolicy else { return false }
        if !write { return true }
        return result.str("approvalsReviewer") == "user" && result.str("model") == model &&
            result.str("cwd") == cwd.path && sandbox["networkAccess"] as? Bool == false &&
            (sandbox["writableRoots"] as? [String])?.allSatisfy { $0 == cwd.path } == true
    }

    public func status() async -> ProviderStatus {
        guard let exe = Tools.find("codex") else { return .init(state: .notInstalled) }
        let runner = ProcessRunner(exe, ["app-server"], cwd: Tools.emptyFolder)
        let answers = Answers()
        runner.onLine = { line, runner in
            guard let message = parseJSON(line), message.str("method") == nil, let id = message.num("id").map(Int.init) else { return }
            if id == 0 {
                runner.write(#"{"method":"initialized","params":{}}"# + "\n"
                    + #"{"method":"account/read","id":1,"params":{"refreshToken":false}}"# + "\n"
                    + #"{"method":"account/rateLimits/read","id":2}"# + "\n"
                    + #"{"method":"model/list","id":3,"params":{"limit":100,"includeHidden":false}}"# + "\n")
            } else if answers.add(id, message) == 3 { runner.stop() }
        }
        runner.write(#"{"method":"initialize","id":0,"params":{"clientInfo":{"name":"onzy","title":"OnZy","version":"0.3"}}}"# + "\n")
        do {
            let out = try await runner.run(input: nil, timeout: 30)
            guard answers[1] != nil else {
                return .init(state: .failed(out.stderr.isEmpty ? "Codex neodpověděl." : String(out.stderr.suffix(300))))
            }
            return Self.parseStatus(account: answers[1], limits: answers[2], models: answers[3])
        } catch { return .init(state: .failed(error.localizedDescription)) }
    }

    static func parseStatus(account: JSON?, limits: JSON?, models: JSON?) -> ProviderStatus {
        // An API key login would be billed per token, so only a ChatGPT login counts.
        guard let a = account?.obj("result")?.obj("account"), a.str("type") == "chatgpt" else { return .init(state: .signedOut) }
        let list = (models?.obj("result")?["data"] as? [JSON]).map(Self.worthwhile)
        return .init(state: .ready, plan: a.str("planType"), windows: limits?.obj("result").map(parseLimits) ?? [],
                     models: list?.isEmpty == false ? list : nil)
    }

    /// All models draw on the same limit, so an older one only gives a worse answer for it.
    /// The service itself says which ones have a successor; should it stop saying so, all of them stay.
    static func worthwhile(_ models: [JSON]) -> [String] {
        let current = models.filter { m in
            let about = m.str("description")?.lowercased() ?? ""
            return !about.hasPrefix("previous generation") && !about.hasPrefix("legacy") && m.str("upgrade") == nil
        }
        return (current.isEmpty ? models : current).compactMap { $0.str("model") ?? $0.str("id") }
    }

    static func parseLimits(_ result: JSON) -> [LimitWindow] {
        func windows(_ bucket: JSON, prefix: String, name: String?) -> [LimitWindow] {
            ["primary", "secondary"].compactMap { key in
                guard let w = bucket.obj(key), let used = w.num("usedPercent") else { return nil }
                let title = windowTitle(minutes: w.num("windowDurationMins"))
                return LimitWindow(id: prefix + key, title: name.map { "\(title), \($0)" } ?? title, usedPercent: used,
                                   resetsAt: w.num("resetsAt").map(Date.init(timeIntervalSince1970:)), modelFamily: name)
            }
        }
        let main = result.obj("rateLimits") ?? [:]
        var all = windows(main, prefix: "", name: nil)
        for (key, value) in (result.obj("rateLimitsByLimitId") ?? [:]).sorted(by: { $0.key < $1.key }) where key != main.str("limitId") {
            if let bucket = value as? JSON { all += windows(bucket, prefix: key + "-", name: bucket.str("limitName") ?? key) }
        }
        return all
    }

    static func windowTitle(minutes: Double?) -> String {
        guard let minutes else { return "Limit" }
        switch minutes {
        case 10080: return "Týden"
        case 1440: return "Den"
        case 40000...45000: return "Měsíc"
        case 1440...: return "\(Int(minutes / 1440)) dní"
        case 60...: return "\(Int(minutes / 60)) hodin"
        default: return "\(Int(minutes)) minut"
        }
    }

    /// The user's own Codex add-ons can drive the browser and the computer,
    /// so its runs start without them. The user's Codex settings are not touched.
    static let isolation = ["plugins", "apps", "hooks", "browser_use", "browser_use_external", "browser_use_full_cdp_access",
                            "computer_use", "multi_agent", "image_generation"].flatMap { ["-c", "features.\($0)=false"] }

    /// With the browser on, the shell goes off: a hostile page must not be able to talk the model
    /// into reading local files and carrying them out through a web address.
    static func toolArguments(_ tools: ToolAccess?) -> [String] {
        guard let tools else { return [] }
        return ["features.shell_tool=false", "features.unified_exec=false", "features.view_image=false",
                "mcp_servers.onzy.url=\"\(tools.url)\"", "mcp_servers.onzy.bearer_token_env_var=\"\(ToolAccess.variable)\"",
                "mcp_servers.onzy.tool_timeout_sec=900", "mcp_servers.onzy.default_tools_approval_mode=\"approve\""].flatMap { ["-c", $0] }
    }

    static func serverSwitches(_ list: String) -> [String] {
        let servers = (try? JSONSerialization.jsonObject(with: Data(list.utf8))) as? [JSON] ?? []
        return servers.compactMap { $0.str("name") }.flatMap { ["-c", "mcp_servers.\($0).enabled=false"] }
    }

    public func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply {
        guard let exe = Tools.find("codex") else { throw ProviderError("Codex není nainstalovaný.") }
        let write = writer != nil
        guard write == (access != .read), !write || (writer == ModelRef(.chatgpt, model) && folder != nil && project == folder && tools == nil),
              tools == nil || folder == nil else { throw ProviderError("Neplatná kombinace oprávnění.") }
        let cwd = folder ?? Tools.emptyFolder
        guard !AgentPaths.protected(cwd), !write || (agentTools != nil && access != .read) else { throw ProviderError("Nepovolená pracovní složka nebo chybějící agent.") }
        let listed = try await ProcessRunner(exe, Self.isolation + ["mcp", "list", "--json"], cwd: cwd).run(input: "", timeout: 30)
        guard listed.status == 0, (try? JSONSerialization.jsonObject(with: Data(listed.lines.joined().utf8))) is [JSON] else { throw ProviderError("Nepodařilo se vypnout doplňky Codexu, krok raději neběžel.") }

        let noFiles = folder == nil && tools == nil ? ["-c", "features.shell_tool=false", "-c", "features.unified_exec=false", "-c", "features.view_image=false"] : []
        let switches = Self.isolation + noFiles + ["-c","sandbox_workspace_write.writable_roots=[]","-c","sandbox_workspace_write.network_access=false"] + Self.serverSwitches(listed.lines.joined(separator: "\n")) + Self.toolArguments(agentTools ?? tools)
        let remote = external?.arguments ?? []
        let profile = try AgentPaths.profile(root:cwd,full:false,broker:write,restrictWrites:false)
        let runner = ProcessRunner(URL(fileURLWithPath:"/usr/bin/sandbox-exec"), ["-p",profile,exe.path] + switches + remote + ["app-server"], cwd: cwd, environment: (agentTools ?? tools)?.environment ?? [:])
        let counter = LiveCounter(ModelRef(.chatgpt, model), live)
        runner.onLine = { line, runner in
            guard let m = parseJSON(line) else { return }
            let params = m.obj("params") ?? [:]
            if let method = m.str("method") {
                if let id = m["id"] {
                    Task {
                        if let response = await Self.approvalResult(method, params, ask: approval) {
                            runner.send(["id": id, "result": response])
                        } else { runner.send(["id": id, "error": ["code": -32601, "message": "unsupported"]]) }
                    }
                    return
                }
                switch method {
                case "item/agentMessage/delta": counter.text(params.str("delta") ?? "")
                case "thread/tokenUsage/updated": if let u = Self.usage(params) { counter.set(u) }
                case "turn/completed": runner.stop()
                default: break
                }
                return
            }
            if m["error"] != nil { runner.stop(); return }
            switch m.num("id") {
            case 0:
                runner.send(["method": "initialized", "params": JSON()])
                runner.send(["method": "thread/start", "id": 1, "params": [
                    "model": model, "cwd": cwd.path, "sandbox": access.sandbox,
                    "approvalPolicy": access.approvalPolicy, "approvalsReviewer": "user",
                    "ephemeral": true, "developerInstructions": write ? system + untrustedDataRule : system + untrustedDataRule + "\nMístní soubory jsou pouze pro čtení. Neprováděj zápis."] as JSON])
            case 1:
                guard let result = m.obj("result"), Self.validThread(result, model: model, cwd: cwd, write: write, full: access == .full), let thread = result.obj("thread")?.str("id") else { runner.stop(); return }
                runner.send(["method": "turn/start", "id": 2, "params": [
                    "threadId": thread, "effort": effort?.reasoning as Any, "input": images.map { ["type": "localImage", "path": $0.path] as JSON }
                        + [["type": "text", "text": prompt, "text_elements": [String]()] as JSON]] as JSON])
            default: break
            }
        }
        runner.send(["method": "initialize", "id": 0, "params": ["clientInfo": ["name": "onzy", "title": "OnZy", "version": "0.3"]]])
        let out = try await runner.run(input: nil, timeout: 1200)
        try Task.checkCancellation()
        return try Self.parseReply(out.lines, stderr: out.stderr, model: model)
    }

    static func usage(_ params: JSON) -> TokenUsage? {
        params.obj("tokenUsage")?.obj("total").map {
            TokenUsage(input: $0.int("inputTokens"), cached: $0.int("cachedInputTokens"), output: $0.int("outputTokens"))
        }
    }

    static func parseReply(_ lines: [String], stderr: String, model: String) throws -> ModelReply {
        var text = "", failure: String?, total = TokenUsage(), windows: [LimitWindow] = [], finished = false
        for m in lines.compactMap(parseJSON) {
            let params = m.obj("params") ?? [:]
            switch m.str("method") {
            case "item/completed":
                if let item = params.obj("item"), item.str("type") == "agentMessage" { text = item.str("text") ?? text }
            case "thread/tokenUsage/updated": total = usage(params) ?? total
            case "account/rateLimits/updated": windows = parseLimits(params)
            case "turn/completed":
                finished = params.obj("turn")?.str("status") == "completed"
                failure = params.obj("turn")?.obj("error")?.str("message") ?? failure
            case nil: failure = m.obj("error")?.str("message") ?? failure
            default: break
            }
        }
        let spent = total.total > 0 ? [ModelRef(.chatgpt, model): total] : [:]
        guard finished, !text.isEmpty else {
            let log = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            throw ProviderError(failure ?? (log.isEmpty ? "ChatGPT nevrátil žádnou odpověď." : String(log.suffix(500))), usage: spent, windows: windows)
        }
        return ModelReply(text: text, usage: spent, windows: windows)
    }

    private final class Answers: @unchecked Sendable {
        private var values: [Int: JSON] = [:]
        private let lock = NSLock()
        func add(_ id: Int, _ value: JSON) -> Int { lock.lock(); defer { lock.unlock() }; values[id] = value; return values.count }
        subscript(id: Int) -> JSON? { lock.lock(); defer { lock.unlock() }; return values[id] }
    }
}
