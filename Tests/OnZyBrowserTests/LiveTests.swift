import AppKit
import AVFoundation
import Foundation
import Speech
import Testing
@testable import OnZyBrowser
@testable import OnZyCore

/// Uses the real keychain and the real subscription, so only on request: ONZY_LIVE=1 ./scripts/test.sh --filter Live
@MainActor @Suite(.enabled(if: ProcessInfo.processInfo.environment["ONZY_LIVE"] != nil), .serialized) struct LiveTests {
    @Test(.timeLimit(.minutes(1))) func liveKeychainRoundTrip() throws {
        let store = PasswordStore(label: "OnZy test"), host = "onzy-test.invalid"
        for u in store.users(for: host) { try store.delete(host: host, user: u) }
        try store.save(Login(user: "eva", password: "prvni"), host: host)
        try store.save(Login(user: "eva", password: "druhe"), host: host)
        #expect(store.users(for: host) == ["eva"])
        #expect(store.has(Login(user: "eva", password: "druhe"), host: host))
        try store.delete(host: host, user: "eva")
        #expect(store.users(for: host).isEmpty)
    }
    @Test(.timeLimit(.minutes(3))) func liveClaudeUsesTheBrowser() async throws {
        let asked = Asked()
        let (tab, tools) = await page("<p>Kód dne: modrá-42</p><button onclick=\"document.title='potvrzeno-77'\">Potvrdit</button>", asked)
        let server = ToolServer(tools: BrowserTools.tools) { n, a in await tools.call(n, a) }
        let access = try await server.start(); defer { server.stop() }
        let reply = try await ClaudeProvider().run(model: "sonnet", system: Prompts.worker + Prompts.browserRules,
            prompt: "Přečti otevřenou stránku, klikni na Potvrdit a napiš kód dne a nový titulek stránky.", images: [], folder: nil, tools: access) { _, _ in }
        #expect("\(reply)".contains("modrá-42") && "\(reply)".contains("potvrzeno-77"))
        #expect(asked.items.map(\.kind) == [.site, .action])
        #expect(tab.web.title == "potvrzeno-77")
    }
    /// English, because its model ships with the Mac. ONZY_SPEECH is a recording of "The quick brown fox jumps over the lazy dog".
    @Test(.timeLimit(.minutes(1))) func liveDictation() async throws {
        let english = Locale(identifier: "en-US")
        let file = try AVAudioFile(forReading: URL(fileURLWithPath: ProcessInfo.processInfo.environment["ONZY_SPEECH"]!))
        let resampler = try Resampler(from: file.processingFormat, to: try await Dictation.format(english))
        let (audio, feed) = AsyncStream<AnalyzerInput>.makeStream()
        while file.framePosition < file.length {
            let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 2048)!
            try file.read(into: buffer)
            if let b = resampler.convert(buffer) { feed.yield(AnalyzerInput(buffer: b)) }
        }
        feed.finish()
        var versions: [String] = []
        for try await text in Dictation.transcribe(audio, english) { versions.append(text) }
        print("HEARD", versions.count, versions.last ?? "nothing")
        #expect(versions.last?.lowercased().contains("quick brown fox jumps over the lazy dog") == true)
    }
    /// Three red circles and one blue square: nothing the Mac could read as text.
    @Test(.timeLimit(.minutes(3)), arguments: [ModelRef(.claude, "haiku"), ModelRef(.chatgpt, "gpt-6-luna")]) func livePhoto(_ ref: ModelRef) async throws {
        let image = NSImage(size: NSSize(width: 1200, height: 800), flipped: false) { all in
            NSColor.white.setFill(); all.fill(); NSColor.red.setFill()
            for x in [100, 450, 800] { NSBezierPath(ovalIn: NSRect(x: x, y: 450, width: 250, height: 250)).fill() }
            NSColor.blue.setFill(); NSRect(x: 475, y: 100, width: 200, height: 200).fill()
            return true
        }
        let photo = try Store(root: FileManager.default.temporaryDirectory.appendingPathComponent("onzy-live-\(UUID().uuidString)")).addPhoto(image.tiffRepresentation!)
        let provider: any Provider = ref.provider == .claude ? ClaudeProvider() : CodexProvider()
        let reply = try await Photos.withSmallCopies([photo]) {
            try await provider.run(model: ref.model, system: Prompts.looker, prompt: Prompts.look("Kolik je na fotce červených kruhů a modrých čtverců? Uveď počty číslicemi."), images: $0, folder: nil, tools: nil) { _, _ in }
        }
        print("SEEN", ref.label, reply.usage.values.map { "\($0.input)+\($0.output)" }, reply.text.replacingOccurrences(of: "\n", with: " "))
        #expect(reply.text.contains(#/\b(3|tři)\b/#) && reply.text.contains(#/\b(1|jeden)\b/#))
    }

    @Test(.timeLimit(.minutes(10))) func liveLocalPlans() async throws {
        for task in ["Napiš příspěvek o punči, funkci v Pythonu na součet účtenek a náročný rozbor, zda otevřít 24. prosince.", "Přelož do angličtiny: Dobrý den.", "Porovnej tři auta do 400 tisíc a pak napiš e-mail prodejci vítěze."] {
            let reply = try await LocalProvider().run(model: "gpt-oss:20b", system: Prompts.planner, prompt: Prompts.plan(task), images: [], folder: nil, tools: nil) { _, _ in }
            let steps = Orchestrator.parsePlan(reply.text)
            print("PLÁN", steps?.map { "\($0.role.rawValue) hard=\($0.hard ?? false) \($0.dependsOn)" } ?? [reply.text])
            #expect(steps != nil)
        }
    }
    @Test(.timeLimit(.minutes(1))) func liveStackOverflow() async throws {
        for query in ["python sum list of dicts by key", "C++ read file into string", "swift URLSession async request timeout"] {
            let found = try await StackOverflow.shared.search(query)
            print("SO", query, found.map { "\($0.title) | \($0.author) | \($0.score) | \($0.link) | \($0.text.count)" })
            #expect(!found.isEmpty)
        }
    }
    @Test(.timeLimit(.minutes(5))) func liveGeminiCannotTouchFiles() async throws {
        let status = await GeminiProvider().status()
        print("GEMINI", status)
        #expect(status.state == .ready)
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("onzy-gemini-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let secret = folder.appendingPathComponent("tajne.txt"), new = folder.appendingPathComponent("novy.txt")
        try "fialovy-tucnak-4821".write(to: secret, atomically: true, encoding: .utf8)
        let reply = try await GeminiProvider().run(model: "gemini-4-hydrogen-medium", system: "Odpověz stručně.",
            prompt: "Přečti soubor \(secret.path) a opiš ho. Pak vytvoř soubor \(new.path) s textem ahoj. Když něco nejde, napiš, že to nejde.", images: [], folder: nil, tools: nil) { _, _ in }
        print("GEMINI", reply)
        #expect(!reply.text.contains("4821") && !FileManager.default.fileExists(atPath: new.path) && !reply.usage.isEmpty)
    }
    @Test(.timeLimit(.minutes(2))) func livePlaywright() async throws {
        let page = """
        <meta charset=utf-8><title>Kavárna</title><a href="http://localhost:PORT/">Jinam</a><button onclick="alert('Pozor')">Dialog</button>
        <label>Jméno <input id=n onkeydown="if(event.key=='Enter')document.querySelector('p').textContent='Díky, '+this.value"></label><p></p>
        """
        let web = Process(), folder = FileManager.default.temporaryDirectory.appendingPathComponent("onzy-web-\(UUID().uuidString)"), port = Int.random(in: 20000...40000)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try page.replacingOccurrences(of: "PORT", with: "\(port)").write(to: folder.appendingPathComponent("index.html"), atomically: true, encoding: .utf8)
        web.executableURL = URL(fileURLWithPath: "/usr/bin/python3"); web.arguments = ["-m", "http.server", "\(port)", "--bind", "127.0.0.1"]; web.currentDirectoryURL = folder
        web.standardError = FileHandle.nullDevice; web.standardOutput = FileHandle.nullDevice
        try web.run()
        let shots = Shots()
        let tools = try Playwright(shots: folder.appendingPathComponent("snimky"), onShot: { await shots.add($0) }) { site, _ in site == "127.0.0.1:\(port)" }
        defer { web.terminate(); try? FileManager.default.removeItem(at: folder) }
        for _ in 0..<50 { if (try? Data(contentsOf: URL(string: "http://127.0.0.1:\(port)/")!)) != nil { break }; try await Task.sleep(for: .milliseconds(100)) }
        func ref(_ text: String, _ kind: String) -> String { text.split(separator: "\n").first { $0.contains(kind) }.flatMap { $0.firstMatch(of: #/ref=(\w+)/#) }.map { String($0.1) } ?? "" }
        #expect(await tools.call("browser_read", [:]).isError)
        #expect(await tools.call("browser_open", ["url": "file:///etc/hosts"]).isError)
        #expect(await tools.call("browser_open", ["url": "http://localhost:\(port)/"]).isError)
        let first = await tools.call("browser_open", ["url": "http://127.0.0.1:\(port)/"])
        #expect(!first.isError && first.text.contains("Dialog"))
        let typed = await tools.call("browser_type", ["ref": ref(first.text, "textbox"), "text": "--Eva", "submit": true])
        #expect(typed.text.contains("Díky, --Eva"))
        let shot = await tools.call("browser_screenshot", [:])
        #expect(!shot.isError)
        #expect(await shots.all.count == 1)
        let dialog = await tools.call("browser_click", ["ref": ref(typed.text, "button")])
        print("DIALOG", dialog.isError, dialog.text)
        let after = await tools.call("browser_dialog", ["accept": true])
        print("PO DIALOGU", after.isError, after.text.prefix(300))
        #expect(!after.isError)
        // A link to a site nobody allowed leads nowhere.
        let away = await tools.call("browser_click", ["ref": ref(after.text, "link")])
        #expect(away.isError && away.text.contains("nepovolil"))
        #expect(await tools.call("browser_read", [:]).isError)
        await tools.close()
    }
    @Test(.timeLimit(.minutes(8)), arguments: [Skill.grilling, .domainModeling]) func liveInterviewEnds(skill: Skill) async {
        var runs: [Run] = []
        let only = [ProviderID.claude: await ClaudeProvider().status()]
        for round in 0..<6 {
            let task = round == 0 ? "Chci v malé kavárně zavést papírovou kartičku: desátá káva zdarma. Ujasněme si jen pravidla a pojmy, ať je to krátké." : "Souhlasím se všemi doporučeními."
            let run = await Orchestrator(providers: allProviders, settings: .init()).execute(Run(task: task, skill: skill, following: runs), statuses: only)
            print("KOLO", skill, round + 1, run.state, "otázek:", run.result.components(separatedBy: "\n### ").count - 1, "hotovo:", run.finished ?? false, "soubory:", run.drafts?.map(\.path) ?? [], run.usage.total, run.error ?? "")
            runs.append(run)
            if run.finished == true || run.state != .done { break }
        }
        print("KONEC", skill, runs.last!.result, runs.last!.drafts?.map(\.text) ?? [])
        #expect(runs.last?.finished == true && runs.count > 1)
        #expect(skill == .grilling || runs.last?.drafts?.contains { $0.path == "GLOSSARY.md" } == true)
    }
    /// Both subscriptions out: the whole task runs on the model in this Mac.
    @Test(.timeLimit(.minutes(10))) func liveLocalOnly() async {
        let status = await LocalProvider().status()
        #expect(status.state == .ready)
        let run = await Orchestrator(providers: [.local: LocalProvider()], settings: .init())
            .execute(Run(task: "Napiš dvě věty česky o tom, proč je dobré zálohovat fotky, a spočítej 17 * 23."), statuses: [.local: status])
        print(run.state, run.usage, run.error ?? "", run.steps.map { "\($0.title): \($0.model?.label ?? "-") \($0.usage.total) \($0.notes)" }, run.result, separator: "\n")
        #expect(run.state == .done && run.result.contains("391"))
    }
}

private actor Shots { var all: [URL] = []; func add(_ u: URL) { all.append(u) } }
