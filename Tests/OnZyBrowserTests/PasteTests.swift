import AppKit
import Foundation
import Testing
@testable import OnZy
@testable import OnZyCore

/// Uses its own clipboard and folder; the person's are left alone.
@MainActor @Suite(.serialized) struct PasteTests {
    let board = NSPasteboard.withUniqueName()
    let model: AppModel
    let png: Data
    init() {
        _ = NSApplication.shared
        model = AppModel(store: Store(root: FileManager.default.temporaryDirectory.appendingPathComponent("onzy-paste-\(UUID().uuidString)")), board: board)
        let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 40, pixelsHigh: 30, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        png = rep.representation(using: .png, properties: [:])!
    }
    /// Returns true when the key went on to the text field.
    @discardableResult func press(_ modifier: NSEvent.ModifierFlags) -> Bool {
        let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifier, timestamp: 0, windowNumber: 0, context: nil, characters: "v", charactersIgnoringModifiers: "v", isARepeat: false, keyCode: 9)!
        return !model.takesKey(key)
    }

    @Test func pictureIsPastedWithTheKeyboard() {
        board.clearContents(); board.setData(png, forType: .png)
        #expect(!press(.command) && model.photos.count == 1)
        #expect(!press(.control) && model.photos.count == 2)
        #expect(press([.command, .shift]) && model.photos.count == 2)
    }
    @Test func fileFromFinderIsPasted() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("onzy-\(UUID().uuidString).png")
        try png.write(to: file); defer { try? FileManager.default.removeItem(at: file) }
        board.clearContents(); board.writeObjects([file as NSURL])
        #expect(!press(.command) && model.photos.count == 1)
    }
    @Test func textStaysText() {
        board.clearContents(); board.setString("ahoj", forType: .string)
        #expect(press(.command) && model.photos.isEmpty)
        // A spreadsheet copies cells as text and as a picture.
        board.setData(png, forType: .png)
        #expect(press(.command) && model.photos.isEmpty)
    }
}

extension PasteTests {
    @Test func browserIsIsolatedFromAgent() {
        model.settings.effort = .medium
        model.folder = FileManager.default.temporaryDirectory
        #expect(model.usesAgent)
        model.useBrowser = true
        #expect(!model.usesAgent)
        #expect(model.folder == nil)
        model.folder = FileManager.default.temporaryDirectory
        #expect(!model.useBrowser)
    }
}

import SwiftUI
extension PasteTests {
    @Test func workspaceFitsBothAppearances() throws {
        for scheme in [ColorScheme.light, .dark] {
            let view = NSHostingView(rootView: MainView(model: model).environment(\.colorScheme, scheme))
            let window = NSWindow(contentRect: NSRect(x:0,y:0,width:1040,height:640),styleMask:[.titled,.resizable],backing:.buffered,defer:false)
            window.contentView = view
            view.layoutSubtreeIfNeeded()
            #expect(view.fittingSize.width <= 1040)
            #expect(view.fittingSize.height <= 640)
            if let path = ProcessInfo.processInfo.environment["ONZY_PREVIEW"], let rep = view.bitmapImageRepForCachingDisplay(in:view.bounds) {
                view.cacheDisplay(in:view.bounds, to:rep)
                try rep.representation(using:.png, properties:[:])?.write(to:URL(fileURLWithPath:path + (scheme == .light ? "-light.png" : "-dark.png")))
            }
        }
    }
}

extension PasteTests {
    @Test func settingsSectionsRender() {
        let view = SettingsView(model:model)
        #expect(view.sections.count == 12)
        for section in view.sections {
            model.preferences = section
            let host = NSHostingView(rootView:view)
            host.frame = NSRect(x:0,y:0,width:830,height:610)
            host.layoutSubtreeIfNeeded()
            #expect(host.fittingSize.width <= 830)
        }
    }
}

extension PasteTests {
    @Test func workspaceAccessAndProviderSwitching() {
        #expect(model.access == .workspace)
        model.wholeMacAccess = true
        #expect(model.access == .full)
        model.wholeMacAccess = false
        model.settings.effort = .medium
        model.statuses[.claude] = .init(state:.ready, models:["opus","sonnet","haiku"])
        model.statuses[.chatgpt] = .init(state:.ready, models:["gpt-6.3-astra","gpt-6.2-sol","gpt-6.1-terra","gpt-6-luna"])
        for id in [ProviderID.claude, .chatgpt, .claude] {
            model.selectProvider(id)
            #expect(model.usesAgent && model.canAnswer && model.settings.effort == .medium)
            #expect(model.writer?.provider == id)
            #expect(model.writers.map(\.provider) == [id, id == .claude ? .chatgpt : .claude])
            model.newTask()
            #expect(model.access == .workspace)
        }
        #expect(model.writers == [ModelRef(.claude,"sonnet"), ModelRef(.chatgpt,"gpt-6.1-terra")])
        model.settings.effort = .high
        #expect(model.writers == [ModelRef(.claude,"opus"), ModelRef(.chatgpt,"gpt-6.3-astra")])
        // An exhausted service hands over to the other one.
        model.statuses[.claude]?.windows = [.init(id:"5h",title:"5 hodin",usedPercent:97,resetsAt:Date().addingTimeInterval(600))]
        #expect(model.writers == [ModelRef(.chatgpt,"gpt-6.3-astra"), ModelRef(.claude,"opus")])
        model.statuses[.claude]?.windows = []
        model.settings.effort = .free
        #expect(!model.usesAgent && model.settings.priority == .claude)
        model.folder = FileManager.default.temporaryDirectory
        #expect(model.usesAgent && model.writers.first == ModelRef(.claude,"haiku"))
    }
}

extension PasteTests {
    @Test func sidebarGroupsCountEachModelOnce() {
        #expect(model.modelsExpanded)
        model.settings.off = [.copilot]
        model.statuses[.claude] = .init(state: .ready, models: ["opus", "haiku"])
        model.statuses[.gemini] = .init(state: .ready, models: ["gemini-test"])
        model.statuses[.local] = .init(state: .ready, models: ["local:latest"])
        model.usage = [
            .init(model: .init(.claude, "claude-opus-5-5"), usage: .init(input: 10, cached: 3, output: 4)),
            .init(model: .init(.chatgpt, "gpt-old"), usage: .init(output: 5)),
            .init(model: .init(.copilot, "auto"), usage: .init(input: 6)),
            .init(model: .init(.local, "local:latest"), usage: .init(input: 7))
        ]
        model.live[UUID()] = .init(model: .init(.gemini, "gemini-test"), usage: .init(output: 8))
        let groups = model.modelUsageGroups
        #expect(groups.map(\.name) == ["Claude", "ChatGPT", "Free", "Local"])
        #expect(groups.flatMap(\.providers) == ProviderID.allCases)
        #expect(groups.map(\.total) == [14, 5, 14, 7])
        #expect(groups.map(\.estimated) == [false, false, true, false])
        #expect(groups.first?.rows.map(\.model.model) == ["claude-opus-5-5", "haiku"])
        #expect(groups.flatMap(\.rows).reduce(0) { $0 + $1.usage.total } == model.tokenTotals.reduce(0) { $0 + $1.usage.total })
    }

    @Test func sidebarAdaptsToItsContent() {
        model.period = .month
        model.statuses[.local] = .init(state: .ready, models: (1...35).map { "local-\($0)" })
        let size = NSSize(width: 230, height: 500)
        let host = NSHostingController(rootView: SidebarUsage(model: model))
        let expanded = host.sizeThatFits(in: size)
        #expect(expanded.width <= size.width)
        #expect(expanded.height <= size.height)
        #expect(expanded.height > 315)
        model.modelsExpanded = false
        let compact = NSHostingController(rootView: SidebarUsage(model: model)).sizeThatFits(in: size)
        #expect(compact.width <= size.width)
        #expect(compact.height < 220)
        #expect(model.period == .month)
    }
}

extension PasteTests {
    private func installed() throws -> AppModel {
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("onzy-dev-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        return AppModel(store: Store(root: base.appendingPathComponent("data")), board: board, app: base.appendingPathComponent("Fake.app"))
    }
    @Test func developerModeTakesOverTheMessageField() throws {
        let model = try installed()
        model.settings.effort = .free
        model.useBrowser = true
        model.setDeveloping(true)
        #expect(model.developing && model.usesAgent && !model.useBrowser && model.settings.effort == .medium)
        // Opening an older conversation must not quietly send the next message elsewhere.
        model.newTask()
        #expect(model.developing)
        model.setDeveloping(false)
        #expect(!model.developing)
    }
    @Test func agentStaysBusyUntilTheNewVersionIsReady() throws {
        let model = try installed()
        var run = Run(task: "větší písmo", folder: model.project.root)
        model.liveChange = .init(run: run, steps: [Step(role: .coding, title: "první pokus")])
        run.task += " a výpis chyb"; run.state = .done
        run.steps = [Step(role: .coding, title: "oprava")]
        model.update(run)
        #expect(model.activeRun?.task == "větší písmo")
        #expect(model.activeRun?.steps.map(\.title) == ["první pokus", "oprava"])
    }
    @Test func onlyEarlierChangesOfOnZyAreRemembered() throws {
        let model = try installed()
        var mine = Run(task: "větší písmo", folder: model.project.root); mine.result = "hotovo"
        var web = Run(task: "z webu"); web.result = "cizí text"; web.browserTask = true
        let context = model.developmentContext([mine, web])
        #expect(context?.contains("větší písmo") == true && context?.contains("cizí text") == false)
    }
}

extension PasteTests {
    private func ask(_ phone: PhoneLink, _ method: String, _ path: String, _ body: [String: Any] = [:], cookie: String? = nil, host: String = "10.0.0.2:47303", header: Bool = true) async -> (PhoneServer.Reply, [String: Any]) {
        var headers = ["host": host, "user-agent": "iPhone"]
        if header { headers["x-onzy"] = "1" }
        headers["cookie"] = cookie
        let reply = await phone.respond(.init(method: method, path: path, headers: headers, body: try! JSONSerialization.data(withJSONObject: body)), host: "10.0.0.2")
        return (reply, (try? JSONSerialization.jsonObject(with: reply.body)) as? [String: Any] ?? [:])
    }
    @Test func phoneNeedsPairing() async throws {
        let phone = model.phone
        #expect(!phone.access.enabled)
        #expect(await ask(phone, "GET", "/").0.status == "200 OK")
        #expect(await ask(phone, "GET", "/", host: "evil.test:47303").0.status.hasPrefix("403"))
        #expect(await ask(phone, "GET", "/state").0.status.hasPrefix("401"))
        #expect(await ask(phone, "POST", "/send", ["text": "ahoj"]).0.status.hasPrefix("401"))
        #expect(await ask(phone, "POST", "/pair", ["code": "x"]).0.status.hasPrefix("403"))
        phone.newCode()
        let code = phone.access.code!.text
        let paired = await ask(phone, "POST", "/pair", ["code": code]).0
        let cookie = try #require(paired.cookie?.components(separatedBy: ";").first)
        #expect(paired.cookie?.contains("HttpOnly; SameSite=Strict") == true)
        #expect(await ask(phone, "GET", "/state", cookie: cookie).0.status == "200 OK")
        #expect(await ask(phone, "GET", "/state", cookie: cookie, header: false).0.status.hasPrefix("403"))
        #expect(await ask(phone, "POST", "/stop", ["run": UUID().uuidString], cookie: cookie).0.status.hasPrefix("409"))
        phone.remove(phone.access.devices[0].id)
        #expect(await ask(phone, "GET", "/state", cookie: cookie).0.status.hasPrefix("401"))
    }
    @Test func phoneCannotChangeOnZyItself() throws {
        let model = try installed()
        var own = Run(task: "větší písmo", folder: model.project.root.appendingPathComponent("Sources")); own.state = .done
        var other = Run(task: "web", folder: FileManager.default.temporaryDirectory); other.state = .done
        model.runs = [own, other]
        #expect(model.phoneObstacle(own.id) != nil && model.phoneObstacle(other.id) == nil && model.phoneObstacle(nil) == nil)
        guard case .failure = model.phoneSend("větší", thread: own.id) else { Issue.record("sent"); return }
        model.setDeveloping(true)
        guard case .failure = model.phoneSend("ahoj", thread: nil) else { Issue.record("sent"); return }
        #expect(model.runs.count == 2)
    }
    @Test func refusedPhoneTaskLeavesTheMacAsItWas() throws {
        let model = try installed()
        let folder = FileManager.default.temporaryDirectory
        model.folder = folder; model.draft = "rozepsáno"
        guard case .failure = model.phoneSend("ahoj", thread: nil) else { Issue.record("sent"); return }
        #expect(model.folder == folder && model.draft == "rozepsáno" && model.runs.isEmpty)
    }
    @Test func phoneSeesTheConversation() throws {
        var run = Run(task: "Najdi chybu"); run.state = .done; run.result = "Hotovo"
        model.runs = [run]
        let state = model.phoneState(run.id)
        #expect(JSONSerialization.isValidJSONObject(state))
        #expect(((state["runs"] as? [[String: Any]])?.first?["result"] as? String) == "Hotovo")
        #expect(model.phoneState(nil)["runs"] == nil)
    }
    @Test func pairingCodeIsDrawn() { #expect(QRCode.image("http://10.0.0.2:47303/#abc") != nil) }
}

extension PasteTests {
    @Test func tasksMoveBetweenFolders() {
        var run = Run(task: "Úkol"); run.state = .done
        model.runs = [run]
        model.folderName = "  Zahrada "; model.naming = .new(nil); model.finishNaming()
        #expect(model.folders.map(\.name) == ["Zahrada"] && model.newFolder == model.folders[0].id && model.currentFolder?.name == "Zahrada")
        #expect(!model.drop(["obyčejný text"], to: model.folders[0].id))
        #expect(model.drop([AppModel.dragText(run.id)], to: model.folders[0].id))
        model.selection = run.id
        #expect(model.newFolder == nil && model.currentFolder?.name == "Zahrada")
        #expect(model.automaticWorkspace([], model.currentFolder) != model.automaticWorkspace([], nil))
        run.automaticWorkspace = true; run.folder = URL(fileURLWithPath: "/tmp/puvodni")
        #expect(model.automaticWorkspace([run], model.currentFolder).path == "/tmp/puvodni")
        model.removeFolder(model.folders[0].id)
        #expect(model.folders.isEmpty && model.runs.count == 1 && model.currentFolder == nil)
    }
}
