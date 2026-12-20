import AppKit
import Foundation
import Testing
@testable import OnZyCore

let ready: [ProviderID: ProviderStatus] = [.claude: .init(state: .ready), .chatgpt: .init(state: .ready)]

final class FakeProvider: Provider, @unchecked Sendable {
    let id: ProviderID
    let handler: @Sendable (String, String, String) async throws -> ModelReply
    init(_ id: ProviderID, _ handler: @escaping @Sendable (String, String, String) async throws -> ModelReply) { self.id = id; self.handler = handler }
    func status() async -> ProviderStatus { .init(state: .ready) }
    func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply { try await handler(model, system, prompt) }
}
func answer(_ p: ProviderID, _ model: String, _ system: String, plan: String = twoSteps) -> ModelReply {
    let text = system == Prompts.planner ? plan : system == Prompts.reviewer
        ? "\(Prompts.notesMarker)\nv pořádku\n\(Prompts.resultMarker)\nHOTOVO" : "výstup \(model)"
    return ModelReply(text: text, usage: [ModelRef(p, model): TokenUsage(input: 10, output: 5)])
}
let twoSteps = #"{"steps":[{"title":"A","kind":"coding","instructions":"a","dependsOn":[]},{"title":"B","kind":"writing","instructions":"b","dependsOn":[1]}]}"#

/// The first usable model in the list always wins.
var fixed: Settings { var s = Settings(); s.spread = false; return s }

@Test func claudeReply() throws {
    let lines = [
        #"{"type":"rate_limit_event","rate_limit_info":{"unifiedWindows":{"five_hour":{"utilization":0.08,"resetsAt":1797679800},"seven_day":{"utilization":0.56,"resetsAt":1798005600}}}}"#,
        #"{"type":"result","is_error":false,"result":"OK","modelUsage":{"claude-haiku-5-5":{"inputTokens":2,"outputTokens":4,"cacheReadInputTokens":649,"cacheCreationInputTokens":3455}}}"#]
    let r = try ClaudeProvider.parseReply(lines, stderr: "")
    #expect(r.text == "OK")
    #expect(r.usage == [ModelRef(.claude, "claude-haiku-5-5"): TokenUsage(input: 4106, cached: 649, output: 4)])
    #expect(r.windows.map(\.id) == ["5h", "7d"])
    #expect(abs(r.windows[1].usedPercent - 56) < 0.001)
}
@Test func claudeErrorKeepsUsage() {
    let line = #"{"type":"result","is_error":true,"result":"limit","modelUsage":{"m":{"inputTokens":7}}}"#
    #expect { try ClaudeProvider.parseReply([line], stderr: "") } throws: { ($0 as? ProviderError)?.usage.values.first?.input == 7 }
}
@Test func claudeUsageText() {
    let now = Date(timeIntervalSince1970: 1797676298) // 19 Dec 2026, 11:31 Prague
    let w = ClaudeProvider.parseUsageText("""
    You are currently using your subscription
    Current session: 10% used · 4h 3m of 5h · resets Dec 19 at 12:30pm (Europe/Prague)
    Current week (all models): 57% used · day 4 of 7 · resets Dec 23 at 7am (Europe/Prague)
    Current week (Opus only): 91% used · resets Jan 2 at 7am (Europe/Prague)
    """, now: now)
    #expect(w.map(\.usedPercent) == [10, 57, 91])
    #expect(w[0].resetsAt == Date(timeIntervalSince1970: 1797679800))
    #expect(w[1].resetsAt == Date(timeIntervalSince1970: 1798005600))
    #expect(w[2].modelFamily == "opus")
    #expect(w[2].resetsAt! > now)
}
@Test func codexReply() throws {
    let usage = #"{"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"total":{"inputTokens":100,"cachedInputTokens":40,"outputTokens":9}}}}"#
    let ok = [#"{"method":"item/completed","params":{"item":{"type":"agentMessage","text":"Připravuji"}}}"#,
              #"{"method":"item/completed","params":{"item":{"type":"agentMessage","text":"Ahoj"}}}"#, usage,
              #"{"method":"account/rateLimits/updated","params":{"rateLimits":{"primary":{"usedPercent":3,"windowDurationMins":300}}}}"#,
              #"{"method":"turn/completed","params":{"turn":{"status":"completed","error":null}}}"#]
    let r = try CodexProvider.parseReply(ok, stderr: "", model: "gpt-6.2-sol")
    #expect(r.text == "Ahoj" && r.windows.first?.usedPercent == 3)
    #expect(r.usage.values.first == TokenUsage(input: 100, cached: 40, output: 9))
    #expect { try CodexProvider.parseReply([usage, #"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"limit"}}}}"#], stderr: "", model: "x") }
        throws: { ($0 as? ProviderError)?.message == "limit" && ($0 as? ProviderError)?.usage.count == 1 }
}
@Test func codexAddOnsAreSwitchedOff() {
    #expect(CodexProvider.isolation.contains("features.plugins=false") && CodexProvider.isolation.contains("features.computer_use=false"))
    #expect(CodexProvider.serverSwitches(#"[{"name":"node_repl"}]"#) == ["-c", "mcp_servers.node_repl.enabled=false"])
}
final class Log: @unchecked Sendable { var items: [(ModelRef, TokenUsage)] = [] }
@Test func claudeLiveCountEndsExact() {
    let log = Log()
    let stream = ClaudeProvider.Stream(LiveCounter(ModelRef(.claude, "opus")) { log.items.append(($0, $1)) })
    for message in 1...2 {
        stream.read(#"{"type":"stream_event","event":{"type":"message_start","message":{"model":"claude-opus-5-5","usage":{"input_tokens":100,"output_tokens":1}}}}"#)
        stream.read(#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"nějaký text"}}}"#)
        stream.read(#"{"type":"stream_event","event":{"type":"message_delta","usage":{"input_tokens":100,"output_tokens":20}}}"#)
        #expect(log.items.last?.1 == TokenUsage(input: 100 * message, output: 20 * message))
    }
    #expect(log.items.last?.0.model == "claude-opus-5-5")
}
@Test func allModelsAreListed() {
    let available = [ModelRef(.claude, "opus"), ModelRef(.claude, "haiku"), ModelRef(.chatgpt, "gpt-6-luna")]
    let used = [ModelTotal(model: ModelRef(.chatgpt, "gpt-old"), usage: .init(input: 9)), ModelTotal(model: ModelRef(.claude, "claude-opus-5-5"), usage: .init(input: 5))]
    #expect(modelRows(available, used).map(\.model.model) == ["claude-opus-5-5", "haiku", "gpt-6-luna", "gpt-old"])
}
@Test func cancelledWorkIsStillCounted() async {
    let log = Log()
    let p: [ProviderID: any Provider] = [.claude: SlowProvider()]
    let task = Task { await Orchestrator(providers: p, settings: .init(), onUsage: { for (m, u) in $1 { log.items.append((m, u)) } }).execute(Run(task: "t"), statuses: ready) }
    while !SlowProvider.started.value { await Task.yield() }
    task.cancel()
    let run = await task.value
    #expect(run.state == .cancelled && run.usage.total == 7 && log.items.first?.1.total == 7)
}
final class Flag: @unchecked Sendable { private let l = NSLock(); private var v = false; var value: Bool { get { l.lock(); defer { l.unlock() }; return v } set { l.lock(); v = newValue; l.unlock() } } }
struct SlowProvider: Provider {
    static let started = Flag()
    let id = ProviderID.claude
    func status() async -> ProviderStatus { .init(state: .ready) }
    func run(model: String, system: String, prompt: String, images: [URL], folder: URL?, tools: ToolAccess?, live: @escaping LiveUsage) async throws -> ModelReply {
        live(ModelRef(.claude, model), TokenUsage(input: 7)); Self.started.value = true
        try await Task.sleep(for: .seconds(60)); throw ProviderError("x")
    }
}
@Test func codexStatus() {
    let limits = parseJSON(#"{"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1730947200},"secondary":{"usedPercent":5,"windowDurationMins":10080}},"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":25}}}}}"#)
    let models = parseJSON(#"{"result":{"data":[{"id":"gpt-6.2-sol","model":"gpt-6.2-sol"}]}}"#)
    let s = CodexProvider.parseStatus(account: parseJSON(#"{"result":{"account":{"type":"chatgpt","planType":"plus"}}}"#), limits: limits, models: models)
    #expect(s.state == .ready)
    #expect(s.windows.map(\.title) == ["5 hodin", "Týden"])
    #expect(s.models == ["gpt-6.2-sol"])
    #expect(CodexProvider.parseStatus(account: parseJSON(#"{"result":{"account":{"type":"apikey"}}}"#), limits: nil, models: nil).state == .signedOut)
}
@Test func apiKeysNeverReachTools() {
    let env = Tools.environment(for: URL(fileURLWithPath: "/x/claude"), base: ["ANTHROPIC_API_KEY": "k", "OPENAI_API_KEY": "k", "CLAUDECODE": "1", "HOME": "/h"])
    #expect(env["ANTHROPIC_API_KEY"] == nil && env["OPENAI_API_KEY"] == nil && env["CLAUDECODE"] == nil && env["HOME"] == "/h")
}
@Test func routerSkipsFullProvider() {
    var s = ready
    s[.chatgpt]!.windows = [.init(id: "w", title: "Týden", usedPercent: 95, resetsAt: Date().addingTimeInterval(60))]
    #expect(Router.choose(.coding, settings: .init(), statuses: s).models == [ModelRef(.claude, "sonnet")])
    s[.chatgpt]!.windows[0].resetsAt = Date().addingTimeInterval(-60)
    #expect(Router.choose(.coding, settings: .init(), statuses: s).models.first?.provider == .chatgpt)
    s[.claude]!.windows = [.init(id: "o", title: "Opus", usedPercent: 99, modelFamily: "opus")]
    #expect(Router.choose(.review, settings: .init(), statuses: s).models.map(\.provider) == [.chatgpt])
    #expect(Router.choose(.writing, settings: .init(), statuses: s).models.first?.model == "sonnet")
}
@Test func planParsing() {
    #expect(Orchestrator.parsePlan("```json\n\(twoSteps)\n```")?.map(\.dependsOn) == [[], [0]])
    #expect(Orchestrator.parsePlan("nevím") == nil)
    #expect(Orchestrator.parsePlan(#"{"steps":[]}"#) == nil)
}
@Test func fullRun() async {
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { m, s, _ in answer(.claude, m, s) },
                                         .chatgpt: FakeProvider(.chatgpt) { m, s, _ in answer(.chatgpt, m, s) }]
    let run = await Orchestrator(providers: p, settings: fixed).execute(Run(task: "t"), statuses: ready)
    #expect(run.state == .done && run.result == "HOTOVO" && run.reviewNotes == "v pořádku")
    #expect(run.steps.map { $0.model!.model } == ["sonnet", "gpt-6.2-sol", "sonnet", "opus"])
    #expect(run.usage.total == 60)
}
@Test func fallsBackToOtherProvider() async {
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { m, s, _ in answer(.claude, m, s) },
                                         .chatgpt: FakeProvider(.chatgpt) { _, _, _ in throw ProviderError("limit") }]
    let run = await Orchestrator(providers: p, settings: fixed).execute(Run(task: "t"), statuses: ready)
    #expect(run.state == .done && run.steps[1].model?.provider == .claude && run.steps[1].notes.count == 1)
}
@Test func cancelStopsRun() async {
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { _, _, _ in try await Task.sleep(for: .seconds(60)); throw ProviderError("x") }]
    let task = Task { await Orchestrator(providers: p, settings: .init()).execute(Run(task: "t"), statuses: ready) }
    try? await Task.sleep(for: .milliseconds(50)); task.cancel()
    #expect(await task.value.state == .cancelled)
}
@Test func processStreamsAndCancels() async throws {
    let big = String(repeating: "ž", count: 200_000)
    let out = try await ProcessRunner(URL(fileURLWithPath: "/bin/cat"), []).run(input: big + "\nb", timeout: 10)
    #expect(out.lines == [big, "b"])
    let start = Date()
    let t = Task { try await ProcessRunner(URL(fileURLWithPath: "/bin/sleep"), ["30"]).run(input: "", timeout: 60) }
    try await Task.sleep(for: .milliseconds(100)); t.cancel(); _ = try? await t.value
    #expect(Date().timeIntervalSince(start) < 8)
}
@Test func totalsByPeriod() {
    var cal = Calendar(identifier: .gregorian); cal.timeZone = .gmt
    let now = ISO8601DateFormatter().date(from: "2026-12-19T10:00:00Z")!
    let m = ModelRef(.claude, "a")
    let events = [0.0, 2, 30].map { UsageEvent(date: now.addingTimeInterval(-$0 * 86400), model: m, usage: .init(input: 1)) }
    #expect(totals(events, .day, now: now, calendar: cal).first?.usage.total == 1)
    #expect(totals(events, .month, now: now, calendar: cal).first?.usage.total == 2)
}
@Test func storeRoundTrip() throws {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: root) }
    let store = Store(root: root)
    for _ in 0..<2 { try store.append(.init(model: .init(.claude, "a"), usage: .init(input: 3))) }
    #expect(store.loadUsage().count == 2)
    var run = Run(task: "t"); run.steps = [Step(role: .review, title: "x")]
    try store.save(run)
    #expect(store.loadRuns().first?.state == .cancelled)
}
@Test func labels() {
    #expect(ModelRef(.claude, "claude-opus-5-5").label == "Opus 5.5")
    #expect(ModelRef(.chatgpt, "gpt-6.2-sol").label == "GPT-6.2 Sol")
    #expect(ModelRef(.claude, "opus").label == "Opus")
}
@Test func loginUsesSubscriptionNotConsole() {
    #expect(Login.command(.claude).arguments == ["auth", "login", "--claudeai"])
    #expect(Login.command(.chatgpt).arguments == ["login"])
}
@Test func followUpCarriesConversation() async {
    var first = Run(task: "první"); first.result = "odpověď A"
    let next = Run(task: "druhá", following: [first])
    #expect(next.threadID == first.id)
    let seen = Seen()
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { m, s, prompt in await seen.add(prompt); return answer(.claude, m, s) },
                                         .chatgpt: FakeProvider(.chatgpt) { m, s, prompt in await seen.add(prompt); return answer(.chatgpt, m, s) }]
    _ = await Orchestrator(providers: p, settings: .init()).execute(next, statuses: ready)
    let prompts = await seen.prompts
    #expect(prompts.count == 4 && prompts.allSatisfy { $0.contains("odpověď A") && $0.contains("druhá") })
}
actor Seen { var prompts: [String] = []; func add(_ p: String) { prompts.append(p) } }
@Test func contextKeepsLatestWithinLimit() {
    let runs = (1...5).map { i in var r = Run(task: "t\(i)"); r.result = String(repeating: "x", count: 100); return r }
    let c = Run.context(from: runs, limit: 350)!
    #expect(c.contains("t5") && c.contains("t4") && !c.contains("t1"))
    #expect(Run.context(from: [runs[0]], limit: 50)!.hasSuffix("[zkráceno]"))
}
@Test func runsSavedBeforeConversationsStillLoad() throws {
    let old = #"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","createdAt":0,"task":"t","state":"done","steps":[],"result":"r","reviewNotes":""}"#
    let run = try JSONDecoder().decode(Run.self, from: Data(old.utf8))
    #expect(run.threadID == run.id && run.context == nil)
}

/// Lets callers through only once two of them are waiting.
actor Meeting {
    private var first: CheckedContinuation<Void, Never>?
    func join() async { if let f = first { first = nil; f.resume() } else { await withCheckedContinuation { first = $0 } } }
}
@Test(.timeLimit(.minutes(1))) func independentStepsRunTogether() async {
    let plan = #"{"steps":[{"title":"A","kind":"coding","instructions":"a","dependsOn":[]},{"title":"B","kind":"writing","instructions":"b","dependsOn":[]},{"title":"C","kind":"quick","instructions":"c","dependsOn":[1,2]}]}"#
    let meeting = Meeting()
    let handler: @Sendable (ProviderID, String, String, String) async -> ModelReply = { id, model, system, prompt in
        if system == Prompts.worker, !prompt.contains("<tvuj_krok>\nC") { await meeting.join() }
        return answer(id, model, system, plan: plan)
    }
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { await handler(.claude, $0, $1, $2) }, .chatgpt: FakeProvider(.chatgpt) { await handler(.chatgpt, $0, $1, $2) }]
    let run = await Orchestrator(providers: p, settings: .init()).execute(Run(task: "t"), statuses: ready)
    #expect(run.state == .done && run.steps.allSatisfy { $0.state == .done })
    #expect(run.usage.total == 15 * 5)
}
@Test func ringFollowsWork() {
    func energy(tokensPerSecond: Int, working: Bool) -> Double {
        var m = RingMotion(seed: 1)
        for _ in 0..<300 { m.feed(tokensPerSecond / 60); m.advance(1.0 / 60, working: working) }
        return m.energy
    }
    #expect(energy(tokensPerSecond: 0, working: false) == 0)
    #expect(energy(tokensPerSecond: 0, working: true) > 0.3)
    #expect(energy(tokensPerSecond: 60, working: true) > energy(tokensPerSecond: 0, working: true) + 0.2)
    var m = RingMotion(seed: 3); m.advance(0.1, working: true)
    #expect(abs(m.radius(0) - m.radius(2 * .pi)) < 1e-9)
}

@Test func speechEndsAfterAPause() {
    let t = Date(timeIntervalSince1970: 0)
    var e = EndOfSpeech(now: t)
    #expect(!e.isOver(now: t + 7) && e.isOver(now: t + 9))
    e.heard("ahoj", now: t + 5); e.heard("ahoj", now: t + 6)
    #expect(!e.isOver(now: t + 6.5) && e.isOver(now: t + 7.5))
}

/// A receipt on paper, drawn so that the test needs no picture file.
func picture(_ text: String, side: Int = 1400) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side / 2, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState(); defer { NSGraphicsContext.restoreGraphicsState() }
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSColor.white.setFill(); NSRect(x: 0, y: 0, width: side, height: side / 2).fill()
    (text as NSString).draw(at: NSPoint(x: 60, y: 200), withAttributes: [.font: NSFont.systemFont(ofSize: 60), .foregroundColor: NSColor.black])
    return rep.representation(using: .png, properties: [:])!
}
func temporaryStore() -> Store { Store(root: FileManager.default.temporaryDirectory.appendingPathComponent("onzy-test-\(UUID().uuidString)")) }

@Test func macReadsCzechTextForFree() async throws {
    let photo = try temporaryStore().addPhoto(picture("Účtenka\nŽluťoučký kůň 249 Kč"))
    let found = await Photos.read(photo)
    #expect(found.contains("249") && found.contains("Žluťoučký"), "\(found)")
}
@Test func photosAreShrunkAndCleanedUp() async throws {
    let store = temporaryStore(), a = try store.addPhoto(picture("a", side: 4000)), b = try store.addPhoto(picture("b"))
    let sizes = try await Photos.withSmallCopies([a]) { copies in [a, copies[0]].map { NSImageRep(contentsOf: $0)!.pixelsWide } }
    #expect(sizes == [2400, 768])
    store.dropPhotos(except: [Run(task: "t", photos: [a])])
    #expect(FileManager.default.fileExists(atPath: a.path) && !FileManager.default.fileExists(atPath: b.path))
    #expect(throws: ProviderError.self) { try store.addPhoto(Data("text".utf8)) }
}
@Test(arguments: [true, false]) func modelLooksOnlyWhenNeeded(_ look: Bool) async throws {
    let photo = try temporaryStore().addPhoto(picture("Celkem 249 Kč"))
    let plan = twoSteps.dropLast() + ",\"look\":\(look)}"
    let handler: @Sendable (ProviderID, String, String, String) -> ModelReply = { id, model, system, prompt in
        if system == Prompts.worker { #expect(prompt.contains("249") && prompt.contains("ČERVENÉ AUTO") == look) }
        return system == Prompts.looker ? ModelReply(text: "ČERVENÉ AUTO", usage: [:]) : answer(id, model, system, plan: String(plan))
    }
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { handler(.claude, $0, $1, $2) }, .chatgpt: FakeProvider(.chatgpt) { handler(.chatgpt, $0, $1, $2) }]
    let run = await Orchestrator(providers: p, settings: .init()).execute(Run(task: "t", photos: [photo]), statuses: ready)
    #expect(run.state == .done && run.result == "HOTOVO")
    #expect(run.steps.map(\.role) == [.photos, .planning] + (look ? [.photos] : []) + [.coding, .writing, .review])
    #expect(run.steps[0].model == nil && run.steps[0].usage.total == 0)
    let next = Run(task: "dál", following: [run])
    #expect(next.earlierPhotos == [photo] && next.photos == nil && next.context?.contains("249") == true)
}

@Test func freeModelsGetTextOnly() {
    var s = ready
    for id in ProviderID.free { s[id] = .init(state: .ready) }
    #expect(Router.choose(.quick, settings: .init(), statuses: s).models.first?.provider == .gemini)
    #expect(Router.choose(.quick, settings: .init(), statuses: s, textOnly: false).models.allSatisfy { !$0.provider.isFree })
    #expect(Router.choose(.photos, settings: .init(), statuses: s).models.allSatisfy { !$0.provider.isFree })
    var off = Settings(); off.off = [.gemini]
    #expect(Router.choose(.quick, settings: off, statuses: s).models.first == ModelRef(.claude, "haiku"))
    // With both subscriptions out the free ones carry on.
    s[.claude] = .init(state: .signedOut); s[.chatgpt] = .init(state: .signedOut)
    #expect(Role.settable.filter { $0 != .photos }.allSatisfy { Router.choose($0, settings: .init(), statuses: s).models.first?.provider == .gemini })
}
@Test func folderNeverReachesFreeModel() async {
    var s = ready; s[.gemini] = .init(state: .ready)
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { m, s, _ in answer(.claude, m, s) }, .chatgpt: FakeProvider(.chatgpt) { m, s, _ in answer(.chatgpt, m, s) },
                                         .gemini: FakeProvider(.gemini) { m, s, _ in answer(.gemini, m, s) }]
    let quick = Settings(routing: Dictionary(uniqueKeysWithValues: Role.allCases.map { ($0.rawValue, [ModelRef(.gemini, "g"), ModelRef(.claude, "haiku")]) }))
    let open = await Orchestrator(providers: p, settings: quick).execute(Run(task: "x"), statuses: s)
    let closed = await Orchestrator(providers: p, settings: quick).execute(Run(task: "x", folder: URL(fileURLWithPath: "/tmp")), statuses: s)
    #expect(open.state == .done && open.steps.allSatisfy { $0.model?.provider == .gemini })
    #expect(closed.state == .done && closed.steps.allSatisfy { $0.model?.provider == .claude })
}
@Test func geminiReply() throws {
    #expect(GeminiProvider.parseModels(["gemini-4-neon-medium  Gemini Neon (Medium)", "gemini-helium-high  x", "gemini-helium-medium\tGemini Helium (Medium)", "gemini-4-hydrogen-medium y", "Fetching available models..."])
            == ["gemini-helium-medium", "gemini-4-hydrogen-medium"])
    let ok = #"{"event":"result","result":{"status":"SUCCESS","response":"Ahoj\n","usage":{"input_tokens":10,"output_tokens":5,"thinking_tokens":3,"cache_read_tokens":4,"total_tokens":15}}}"#
    let reply = try GeminiProvider.parseReply([ok], stderr: "", model: "m")
    #expect(reply.text == "Ahoj" && reply.usage == [ModelRef(.gemini, "m"): TokenUsage(input: 10, cached: 4, output: 5)])
    #expect(throws: ProviderError.self) { try GeminiProvider.parseReply([#"{"event":"result","result":{"status":"ERROR","error":"quota"}}"#], stderr: "", model: "m") }
    #expect(ModelRef(.gemini, "gemini-4-hydrogen-medium").label == "Gemini 4 Hydrogen" && ModelRef(.local, "gpt-oss:20b").label == "gpt-oss 20b")
    #expect(parseJSON(GeminiProvider.deny) != nil)
    let quota = #"{"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.75,"reset_time":"2026-12-26T13:25:00Z"}]}]}}}"#
    let window = GeminiProvider.parseUsage([quota]).first
    #expect(window?.title == "Týden" && window?.usedPercent == 25 && window?.resetsAt == Date(timeIntervalSince1970: 1798291500))
}
@Test func copilotReply() throws {
    let lines = [#"{"type":"assistant.message","data":{"content":"Ahoj"}}"#, #"{"type":"assistant.usage","data":{"inputTokens":9,"outputTokens":2,"cacheReadTokens":1}}"#, #"{"type":"result","exitCode":0}"#]
    let reply = try CopilotProvider.parseReply(lines, stderr: "", model: "auto")
    #expect(reply.text == "Ahoj" && reply.usage.values.first == TokenUsage(input: 9, cached: 1, output: 2))
    #expect(throws: ProviderError.self) { try CopilotProvider.parseReply([#"{"type":"result","exitCode":1}"#], stderr: "Error: No authentication", model: "auto") }
    #expect { try CopilotProvider.parseReply([], stderr: "Error: Access denied by policy settings (Request ID: A)", model: "auto") } throws: { $0.localizedDescription.contains("github.com/settings/copilot") }
    #expect(CopilotProvider.signedIn(#"{"users":[{"host":"https://github.com","login":"x"}]}"#) && !CopilotProvider.signedIn(#"{"firstLaunchAt":"2026"}"#))
}
@Test func cloudModelsOfOllamaAreLeftOut() {
    let list = #"{"models":[{"name":"gpt-oss:20b","capabilities":["completion","tools"]},{"name":"qwen:cloud","remote_model":"qwen"},{"name":"big:480b-cloud"},{"name":"embed","capabilities":["embedding"]}]}"#
    #expect(LocalProvider.parseModels(Data(list.utf8)) == ["gpt-oss:20b"])
}
@Test func olderSettingsStillLoad() throws {
    let old = #"{"routing":{},"limitThreshold":80}"#
    #expect(try JSONDecoder().decode(Settings.self, from: Data(old.utf8)).isOff(.gemini) == false)
}

@Test func replacedModelsAreLeftOut() {
    let list = [["model": "gpt-7-sol", "description": "Fast, go-to model."], ["model": "gpt-6.2-sol", "description": "Previous generation model for coding."],
                ["model": "gpt-6-sol", "description": "Legacy model."], ["model": "gpt-5-sol", "description": "Good.", "upgrade": "gpt-7-sol"]]
    #expect(CodexProvider.worthwhile(list) == ["gpt-7-sol"])
    #expect(CodexProvider.worthwhile([list[1]]) == ["gpt-6.2-sol"])
    let choice = Router.choose(.coding, settings: .init(), statuses: [.chatgpt: .init(state: .ready, models: ["gpt-7-sol"])])
    #expect(choice.models == [ModelRef(.chatgpt, "gpt-7-sol")])
}
/// Everything the subscriptions offer plus the free ones.
let everyone: [ProviderID: ProviderStatus] = [
    .claude: .init(state: .ready),
    .chatgpt: .init(state: .ready, models: ["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6-luna"]),
    .gemini: .init(state: .ready, models: ["gemini-helium-medium", "gemini-4-hydrogen-medium"]),
    .copilot: .init(state: .ready, models: ["auto"]), .local: .init(state: .ready, models: ["gpt-oss:20b"])]
func fakes(_ plan: String = twoSteps) -> [ProviderID: any Provider] {
    Dictionary(uniqueKeysWithValues: ProviderID.allCases.map { id in (id, FakeProvider(id) { m, s, _ in answer(id, m, s, plan: plan) } as any Provider) })
}
func plan(hard: Bool) -> String {
    let steps = ["quick", "writing", "coding", "analysis"].map { #"{"title":"\#($0)","kind":"\#($0)","instructions":"x","hard":\#(hard),"dependsOn":[]}"# }
    return #"{"steps":[\#(steps.joined(separator: ","))]}"#
}
@Test func everyModelGetsItsTurn() async {
    var seen: [ModelRef: Date] = [:], used = Set<ModelRef>()
    for round in 0..<16 {
        var o = Orchestrator(providers: fakes(plan(hard: round % 2 == 0)), settings: .init()); o.lastUsed = seen
        let run = await o.execute(Run(task: "t"), statuses: everyone)
        #expect(run.state == .done && run.steps.last?.model == ModelRef(.claude, "opus"))
        for ref in run.steps.compactMap(\.model) { seen[ref] = Date(); used.insert(ref) }
    }
    let all = Set(ProviderID.allCases.flatMap { Settings().available($0, everyone[$0]) })
    #expect(all.count == 11 && all.subtracting(used).isEmpty, "nepoužité: \(all.subtracting(used).map(\.label))")
}
@Test func normalWorkIsFreeAndHardWorkIsNot() async {
    let easy = await Orchestrator(providers: fakes(plan(hard: false)), settings: .init()).execute(Run(task: "t"), statuses: everyone)
    let hard = await Orchestrator(providers: fakes(plan(hard: true)), settings: .init()).execute(Run(task: "t"), statuses: everyone)
    #expect(easy.steps.dropLast().allSatisfy { $0.model!.provider.isFree })
    #expect(hard.steps[0].model!.provider.isFree && hard.steps[1...].allSatisfy { !$0.model!.provider.isFree })
    let local = ModelRef(.local, "gpt-oss:20b"), haiku = ModelRef(.claude, "haiku")
    // One free model that is already working does not hold up the next step.
    #expect(Router.arrange([haiku, local], role: .coding, hard: false, settings: .init(), busy: [local], lastUsed: [:]).first == haiku)
    // Good at counting, poor at Czech.
    #expect(Router.arrange([local, haiku], role: .coding, hard: false, settings: .init(), busy: [], lastUsed: [:]).first == local)
    #expect(Router.arrange([local, haiku], role: .writing, hard: false, settings: .init(), busy: [], lastUsed: [:]).first == haiku)
}
@Test func failedFreeServiceRests() async {
    var p = fakes(plan(hard: false)); let calls = Calls()
    p[.copilot] = FakeProvider(.copilot) { _, _, _ in await calls.add(); throw ProviderError("limit") }
    var only = everyone; only[.gemini] = nil; only[.local] = nil
    let run = await Orchestrator(providers: p, settings: .init()).execute(Run(task: "t"), statuses: only)
    #expect(run.state == .done)
    #expect(await calls.count == 1)
}
actor Calls { var count = 0; func add() { count += 1 } }
@Test func checkCoversEveryModel() async {
    var p: [ProviderID: any Provider] = [:]
    for id in ProviderID.allCases {
        p[id] = FakeProvider(id) { m, _, prompt in
            if m == "gpt-6.1-terra" { throw ProviderError("rozbité") }
            #expect(prompt == Orchestrator.checkTask)
            return ModelReply(text: "13:45\n" + (m == "gpt-oss:20b" ? "Děti byste měli umýt ruce." : "Děti by si měly umýt ruce, než přijdou k obědu, abychom nebyli nemocní."), usage: [ModelRef(id, m): .init(input: 1)])
        }
    }
    let run = await Orchestrator(providers: p, settings: .init()).checkAll(statuses: everyone)
    #expect(run.state == .done && run.steps.count == 11 && run.steps.filter { $0.state == .done }.count == 10)
    #expect(run.result.contains("10 z 11 dostupných modelů, bez chyby 9") && run.result.contains("chyba: čeština") && run.result.contains("rozbité") && run.steps.allSatisfy { $0.model == $0.pinned })
}
@Test func unfinishedPlanIsRepairedOrRedone() async {
    #expect(Orchestrator.parsePlan(String(twoSteps.dropLast()))?.count == 2)
    #expect(Orchestrator.parsePlan(String(twoSteps.dropLast(2)))?.count == 2)
    #expect(Orchestrator.parsePlan("```json\n\(twoSteps.dropLast())\n```")?.count == 2)
    var p = fakes(); p[.local] = FakeProvider(.local) { m, s, _ in answer(.local, m, s, plan: "nevím") }
    let run = await Orchestrator(providers: p, settings: .init()).execute(Run(task: "t"), statuses: ready.merging([.local: .init(state: .ready)]) { $1 })
    #expect(run.state == .done && run.steps.count == 4 && run.steps[0].model!.provider == .claude && run.steps[0].notes.count == 1)
}
@Test func stackOverflowFeedsTheWork() async {
    let asked = Asked(), source = StackOverflow.Source(title: "Sum [dicts]", author: "Eva", link: "https://stackoverflow.com/a/1", text: "POUŽIJ Counter", score: 9, accepted: true)
    let searching = String(twoSteps.dropLast()) + #","search":"python sum dicts"}"#
    func run(_ settings: Settings, _ found: [StackOverflow.Source]?) async -> Run {
        let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { m, s, prompt in await asked.add(s == Prompts.worker ? prompt : ""); return answer(.claude, m, s, plan: searching) }]
        var o = Orchestrator(providers: p, settings: settings)
        o.lookUp = { query in await asked.add("Q:" + query); if let found { return found }; throw ProviderError("limit") }
        return await o.execute(Run(task: "t"), statuses: [.claude: .init(state: .ready)])
    }
    let good = await run(.init(), [source])
    #expect(good.state == .done && good.steps.map(\.role) == [.planning, .lookup, .coding, .writing, .review] && good.steps[1].usage.total == 0)
    #expect(good.result.hasPrefix("HOTOVO") && good.result.contains("- [Sum (dicts)](https://stackoverflow.com/a/1), Eva"))
    let all = await asked.all
    #expect(all.contains("Q:python sum dicts") && all.filter { $0.contains("POUŽIJ Counter") }.count == 2)
    // Out of requests: the task is finished without it.
    let without = await run(.init(), nil)
    #expect(without.state == .done && without.result == "HOTOVO" && without.steps[1].state == .failed)
    var off = Settings(); off.stackOverflow = false
    #expect(await run(off, [source]).steps.allSatisfy { $0.role != .lookup })
}
actor Asked { var all: [String] = []; func add(_ s: String) { all.append(s) } }
@Test func stackOverflowParsing() {
    #expect(StackOverflow.plain("<p>Use <code>a &lt; b</code> &amp; it&#39;s ok</p>\n<pre class=\"x\"><code>if a &amp;&amp; b {}\n</code></pre>") == "Use `a < b` & it's ok\n\n```\nif a && b {}\n\n```")
    let q: [JSON] = [["question_id": 1, "title": "T"], ["question_id": 2, "title": "Prázdná"]]
    let a: [JSON] = [["question_id": 1, "answer_id": 10, "score": 3, "is_accepted": true, "body": "přijatá"], ["question_id": 1, "answer_id": 11, "score": 50, "body": "oblíbená"]]
    #expect(StackOverflow.pick(q, a).map(\.link) == ["https://stackoverflow.com/a/11"])
    #expect(Orchestrator.parseSearch(#"{"search":"  ","steps":[]}"#) == nil)
    #expect(Orchestrator.parseSearch(#"{"search":"a b c d e f g h i j k l","steps":[]}"#) == "a b c d e f g h i j")
}
func temporaryFolder() throws -> URL {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("onzy-test-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
}
@Test func interviewReplyIsTakenApart() {
    let parsed = Skill.parse("Shrnutí\n<<<SOUBOR GLOSSARY.md>>>\n```md\n# Obchod\n```\n<<<KONEC>>>\n<<<SOUBOR ../zle.md>>>\nx\n<<<KONEC>>>\n<<<SOUBOR src/a/docs/adr/0001-volba.md>>>\n# Volba\n<<<KONEC>>>\n<<<HOTOVO>>>")
    #expect(parsed.text == "Shrnutí" && parsed.finished)
    #expect(parsed.files.map(\.path) == ["GLOSSARY.md", "src/a/docs/adr/0001-volba.md"] && parsed.files[0].text == "# Obchod\n")
    #expect(["/etc/GLOSSARY.md", "../GLOSSARY.md", ".git/GLOSSARY.md", "a/../GLOSSARY.md", "README.md", "docs/adr/x.md"].allSatisfy { !Draft.allows($0) })
}
@Test func draftsNeverOverwriteForeignChanges() throws {
    let folder = try temporaryFolder(), outside = try temporaryFolder()
    defer { for f in [folder, outside] { try? FileManager.default.removeItem(at: f) } }
    var draft = Draft(path: "GLOSSARY.md", text: "nové\n")
    try draft.write(to: folder); try draft.write(to: folder)
    #expect(Draft.current("GLOSSARY.md", in: folder) == "nové\n")
    draft.text = "další\n"; draft.base = "nové\n"
    #expect(Draft.pending([draft], in: folder) == [draft])
    try "ruční úprava".write(to: folder.appendingPathComponent("GLOSSARY.md"), atomically: true, encoding: .utf8)
    #expect(throws: ProviderError.self) { try draft.write(to: folder) }
    #expect(Draft.pending([draft], in: folder).isEmpty && Draft.current("GLOSSARY.md", in: folder) == "ruční úprava")
    try FileManager.default.createSymbolicLink(at: folder.appendingPathComponent("docs"), withDestinationURL: outside)
    #expect(throws: ProviderError.self) { try Draft(path: "docs/adr/0001-a.md", text: "x").write(to: folder) }
    #expect(try FileManager.default.contentsOfDirectory(atPath: outside.path).isEmpty)
}
@Test func interviewAsksOneStrongModelAndKeepsDrafts() async {
    let asked = Asked()
    var p = fakes()
    p[.claude] = FakeProvider(.claude) { m, s, prompt in
        await asked.add(prompt); #expect(s.contains("Doporučuji"))
        return ModelReply(text: "### 1. Otázka\n<<<SOUBOR GLOSSARY.md>>>\n# S\n<<<KONEC>>>", usage: [ModelRef(.claude, m): .init(input: 1)])
    }
    var only = everyone; only[.chatgpt] = nil
    let first = await Orchestrator(providers: p, settings: .init()).execute(Run(task: "t", skill: .domainModeling), statuses: only)
    #expect(first.state == .done && first.steps.map(\.model) == [ModelRef(.claude, "opus")] && first.finished == false)
    #expect(first.result == "### 1. Otázka" && first.drafts?.map(\.path) == ["GLOSSARY.md"])
    let next = Run(task: "ano", skill: .domainModeling, following: [first])
    #expect(next.drafts == first.drafts && Run(task: "x", following: [first]).drafts == nil)
    _ = await Orchestrator(providers: p, settings: .init()).execute(next, statuses: only)
    #expect(await asked.all.last!.contains("<soubor cesta=\"GLOSSARY.md\""))
}
@Test func graphifyMapReachesPlanAndWork() async {
    let asked = Asked(), folder = URL(fileURLWithPath: "/tmp"), plan = String(twoSteps.dropLast()) + #","graph":"Router choose"}"#
    let p: [ProviderID: any Provider] = [.claude: FakeProvider(.claude) { m, s, prompt in await asked.add((s == Prompts.planner ? "P:" : s == Prompts.worker ? "W:" : "R:") + prompt); return answer(.claude, m, s, plan: plan) }]
    func run(_ works: Bool) async -> Run {
        var o = Orchestrator(providers: p, settings: .init())
        o.mapFolder = { _ in if works { return FolderMap(summary: "HLAVNÍ ČÁSTI", page: folder, graph: folder) }; throw ProviderError("není nainstalovaný") }
        o.askMap = { _, words in "DETAIL \(words)" }
        return await o.execute(Run(task: "t", folder: folder, skill: .graphify), statuses: [.claude: .init(state: .ready)])
    }
    let good = await run(true), all = await asked.all
    #expect(good.state == .done && good.map == folder && good.steps.map(\.role) == [.lookup, .planning, .lookup, .coding, .writing, .review])
    #expect(all.filter { $0.hasPrefix("P:") && $0.contains("HLAVNÍ ČÁSTI") }.count == 1 && all.filter { $0.hasPrefix("W:") && $0.contains("DETAIL Router choose") }.count == 2)
    let without = await run(false)
    #expect(without.state == .done && without.map == nil && without.steps[0].state == .failed)
}
@Test func graphifySummary() {
    let s = Graphify.summary("# R\n\n## Corpus Check\na\n\n## Summary\n- 5 nodes\n\n## God Nodes (most)\n1. `A`\n\n## Surprising\nz")
    #expect(s == "## Summary\n- 5 nodes\n\n## God Nodes (most)\n1. `A`")
}
@Test func playwrightSites() {
    #expect(Playwright.site(URL(string: "http://localhost:3000/a")!) == "localhost:3000" && Playwright.site(URL(string: "https://Example.com")!) == "example.com")
    #expect(Playwright.site(URL(string: "file:///etc/hosts")!) == nil && Playwright.site(URL(string: "javascript:alert(1)")!) == nil)
}
@Test func stuckDownloadEnds() async throws {
    let stuck = Dictation.Outcome(), start = Date()
    await #expect(throws: ProviderError.self) { try await Dictation.wait(stuck, patience: 0.3, progress: { 0 }, report: { _ in }) }
    #expect(Date().timeIntervalSince(start) < 5)
    // As long as it moves, it may take longer than the patience.
    let moving = Dictation.Outcome(); var done = 0.0
    try await Dictation.wait(moving, patience: 0.5, progress: { done += 0.2; if done > 0.9 { moving.value = .success(()) }; return done }, report: { _ in })
    #expect(done > 0.9)
}
@Test func czechCheckAcceptsEveryCorrectSentence() {
    #expect(Orchestrator.mistakes("13:45\nDěti by si měly umýt ruce, než přijdou k obědu, abychom nebyli nemocní.").isEmpty)
    #expect(Orchestrator.mistakes("13:45\nDěti, měli byste si umýt ruce, než přijdete k obědu, abychom nebyli nemocní.").isEmpty)
    #expect(Orchestrator.mistakes("13:45\nDěti by si měli umýt ruce, než přijdou k obědu, aby nebyli nemocní.") == ["čeština"])
    #expect(Orchestrator.mistakes("13.45\nDěti by jsi měli umít ruce, než přijdou k obědu, aby jsme nebyli nemocný.") == ["čeština"])
    #expect(Orchestrator.mistakes("13:45\nDěti byste měli umýt ruce, než přijdou k obědu, abychom nebyli nemocní.") == ["čeština"])
    #expect(Orchestrator.mistakes("13:45\nDěti, měly byste si umýt ruce, než přijdete k obědu, abychom nebyli nemocní.").isEmpty)
    #expect(Orchestrator.mistakes("13:40\nDěti by si měly umýt ruce, než přijdou k obědu, abychom nebyli nemocní.") == ["počítání"])
}
@Test func recognisesAskingToCheckModels() {
    for yes in ["převezmi aplikaci OnZy a ověř zda fungují všechny modely", "Otestuj všechny modely", "zkontroluj sám sebe", "fungují modely?"] { #expect(Orchestrator.asksForModelCheck(yes), "\(yes)") }
    for no in ["Napiš e-mail kolegovi o schůzce", "Ověř pravopis tohoto textu", "Jaký model auta si koupit, když chci " + String(repeating: "spoustu věcí ", count: 12)] { #expect(!Orchestrator.asksForModelCheck(no), "\(no)") }
}
@Test func longerPauseOverTheInternet() {
    let t = Date()
    var e = EndOfSpeech(now: t, online: true)
    e.heard("Napiš", now: t)
    #expect(!e.isOver(now: t.addingTimeInterval(3)) && e.isOver(now: t.addingTimeInterval(3.6)))
}
@Test func smallLocalModelsOnlyDoSimpleWork() {
    let statuses: [ProviderID: ProviderStatus] = [.local: .init(state: .ready, models: ["gpt-oss:20b", "gemma4:e4b", "qwen3.5:4b"])]
    let quick = Router.choose(.quick, settings: Settings(), statuses: statuses).models
    #expect(quick.contains(ModelRef(.local, "gemma4:e4b")) && quick.contains(ModelRef(.local, "qwen3.5:4b")))
    for role in [Role.planning, .writing, .coding, .analysis, .review] {
        #expect(!Router.choose(role, settings: Settings(), statuses: statuses).models.contains(ModelRef(.local, "gemma4:e4b")), "\(role)")
    }
    // Free and resting, so a simple step goes to one of them before a paid model.
    let order = Router.arrange(quick, role: .quick, hard: false, settings: Settings(), busy: [], lastUsed: [:])
    #expect(order.first?.provider.isFree == true)
}
