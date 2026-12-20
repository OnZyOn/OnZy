import AppKit
import OnZyBrowser
import OnZyCore
import SwiftUI
import UniformTypeIdentifiers
import WebKit

// SwiftUI's @State is a macro whose plugin ships only with full Xcode. All view state lives here,
// so the app also builds with just the Command Line Tools.
@MainActor final class AppModel: ObservableObject {
    @Published var statuses: [ProviderID: ProviderStatus] = [:]
    @Published var runs: [Run]
    /// Open conversation; nil shows a new one.
    @Published var selection: UUID? {
        didSet {
            guard selection != oldValue else { return }
            if selection != nil { newFolder = nil }
            voice.cancel()
            attached = currentRuns.last?.automaticWorkspace == true ? [] : currentRuns.last?.folders ?? []
            skill = currentRuns.last?.skill
            drafts[oldValue] = draft; draftPhotos[oldValue] = photos
            draft = drafts[selection] ?? ""; photos = draftPhotos[selection] ?? []
        }
    }
    @Published var folders: [TaskFolder] { didSet { if folders != oldValue { report { try store.save(folders) } } } }
    /// Where the next new task goes.
    @Published var newFolder: UUID?
    enum Naming: Equatable { case new(UUID?), rename(UUID) }
    @Published var naming: Naming?
    @Published var folderName = ""
    /// What a dragged task is over; the inner nil means outside folders.
    @Published var dropTarget: UUID??
    /// Unsent text stays with its conversation.
    private var drafts: [UUID?: String] = [:]
    private var draftPhotos: [UUID?: [URL]] = [:]
    /// Photos waiting to be sent with the message.
    @Published var photos: [URL] = []
    private var pasteMonitor: Any?
    @Published var prompts: [SavedPrompt] { didSet { report { try store.save(prompts) } } }
    enum Pane { case prompts, browser }
    @Published var pane: Pane?
    @Published var wholeMacAccess = false
    var access: Access { wholeMacAccess ? .full : .workspace }
    @Published var developmentAction: SelfDevelopment.Operation?
    @Published var developmentResult = ""
    @Published var builtApp: URL?
    private var developmentTask: Task<Void,Never>?
    let project = SelfDevelopment()
    /// Developer mode: messages change OnZy itself. Off with every start, except when OnZy reopens after its own change.
    @Published var developing = false
    var liveChange: LiveChange?
    let liveUpdate: LiveUpdate
    let phone: PhoneLink
    var developmentBusy: Bool { developmentAction != nil || activeRun != nil }
    /// Free answers plain text with free models; a folder needs a subscription agent even then.
    var usesAgent: Bool { developing || !useBrowser && skill == nil && (settings.effort != .free || folder != nil) }
    var provider: ProviderID { settings.priority == .claude ? .claude : .chatgpt }
    /// Chosen by effort, no picking: the selected service first, the other one takes over when its limit runs out.
    var writers: [ModelRef] {
        let effort = settings.effort ?? .medium
        let ready = Set(Router.choose(.coding, settings: settings, statuses: statuses, textOnly: false).models)
        let picks = ([provider] + ProviderID.subscriptions.filter { $0 != provider }).compactMap { id in
            let fitting = effort.paid(choices(id))
            return fitting.first { ready.contains($0) } ?? fitting.first
        }
        // An exhausted service steps aside right away.
        return picks.filter(ready.contains) + picks.filter { !ready.contains($0) }
    }
    var writer: ModelRef? { writers.first }
    func selectProvider(_ id: ProviderID) { settings.priority = id }
    @Published var preferences: String? = "Obecné"
    @Published var mcpBusy = false
    private var agent: AgentTools?
    func authenticateMCP(_ logout: Bool) {
        let endpoint = settings.mcpURL ?? ""
        mcpBusy = true
        Task {
            defer { mcpBusy = false }
            do {
                try await MCPConnection(endpoint).authenticate(logout:logout)
                problem = logout ? "MCP odpojeno." : "MCP přihlášení dokončeno."
            } catch { problem = error.localizedDescription }
        }
    }
    @Published var search = ""
    /// Off with every start, so a forgotten switch does not keep the Mac awake for days.
    @Published var keepAwake = false { didSet { awake.set(keepAwake) } }
    private let awake = KeepAwake()
    @Published var showUsage = false
    @Published var modelsExpanded = true
    /// Open limit popovers of the sidebar (a view-local @State needs the Xcode macro plugin).
    /// The sidebar row whose limits and sign-in are open; every row has its own key.
    @Published var openLimits: String?
    /// Bumped whenever the message field should take the keyboard.
    @Published var focusRequest = 0
    private var lastInserted = ""
    @Published var draft = ""
    /// Folder and browser exclude each other: a web page must never get a chance to ask for local files.
    @Published var folder: URL? { didSet { if folder != nil { useBrowser = false; if skill == .playwright { skill = nil } } else { moreFolders = []; if skill == .graphify { skill = nil } } } }
    /// Folders beside the main one; the agent may change files in all of them.
    @Published private(set) var moreFolders: [URL] = []
    var attached: [URL] {
        get { (folder.map { [$0] } ?? []) + moreFolders }
        set { folder = newValue.first; moreFolders = Array(newValue.dropFirst()) }
    }
    @Published var useBrowser = false { didSet { if useBrowser { folder = nil; pane = .browser; if skill == .playwright { skill = nil } } } }
    /// Way of working, kept for the whole conversation.
    @Published var skill: Skill?
    @Published var openDrafts: Set<String> = []
    let browser = BrowserModel()
    @Published var usage: [UsageEvent]
    @Published var period = UsagePeriod.day
    @Published var settings: OnZyCore.Settings { didSet { report { try store.save(settings) } } }
    @Published var openSteps: Set<UUID> = []
    @Published var refreshing = false
    /// Calls in progress by step, not yet in `usage`.
    @Published var live: [UUID: UsageEvent] = [:]
    let rings = RingState()
    let voice = Voice()
    @Published var problem: String?
    @Published var signingIn: ProviderID?

    private let store: Store, board: NSPasteboard
    private let providers: [ProviderID: any Provider] = allProviders
    private var job: Task<Void, Never>?
    private var loginJob: Task<Void, Never>?

    init(store: Store = Store(), board: NSPasteboard = .general, app: URL = Bundle.main.bundleURL) {
        self.store = store; self.board = board
        liveUpdate = LiveUpdate(app: app, storage: store.root)
        phone = PhoneLink(store.root.appendingPathComponent("telefon.json"))
        runs = store.loadRuns(); prompts = store.loadPrompts(); usage = store.loadUsage(); settings = store.loadSettings(); folders = store.loadFolders()
        if let message = store.migrationIssue { problem = message }
        else { store.dropPhotos(except:runs) }
        // The text field only pastes text, so pictures are picked up before the key reaches it.
        pasteMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            MainActor.assumeIsolated { self?.takesKey(event) == true } ? nil : event
        }
        resumeLive()
        phone.model = self
        refresh()
    }

    /// ⌘V or ⌃V with a picture on the clipboard.
    func takesKey(_ event: NSEvent) -> Bool {
        let keys = event.modifierFlags.intersection([.command, .control, .option, .shift])
        guard keys == .command || keys == .control, event.charactersIgnoringModifiers?.lowercased() == "v" else { return false }
        return pastePhotos(into: event.window)
    }
    private func pastePhotos(into window: NSWindow?) -> Bool {
        var view = window?.firstResponder as? NSView
        while let v = view { if v is WKWebView { return false }; view = v.superview }
        return addPhotos(from: board)
    }
    /// True when there was a picture. Copied text that also comes as a picture (from a spreadsheet, say) stays text.
    @discardableResult func addPhotos(from board: NSPasteboard) -> Bool {
        let files = board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true, .urlReadingContentsConformToTypes: [UTType.image.identifier]]) as? [URL] ?? []
        if !files.isEmpty { addPhotos(files); return true }
        let text = board.string(forType: .string)
        guard text == nil || text.flatMap(URL.init(string:))?.scheme?.hasPrefix("http") == true,
              let type = board.availableType(from: [.png, .init(UTType.jpeg.identifier), .init(UTType.heic.identifier), .tiff]), let data = board.data(forType: type) else { return false }
        add { data }
        return true
    }
    func addPhotos(_ files: [URL]) { for file in files { add { try Data(contentsOf: file) } } }
    private func add(_ data: () throws -> Data) {
        guard photos.count < Photos.most else { problem = "K jedné zprávě jde přidat nejvýš \(Photos.most) fotek."; return }
        report { photos.append(try store.addPhoto(data())) }
        focusRequest += 1
    }
    func pickPhotos() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]; panel.allowsMultipleSelection = true
        if panel.runModal() == .OK { addPhotos(panel.urls) }
    }

    /// Conversations, most recently active first. `runs` is kept newest first.
    var threads: [Conversation] {
        var order: [UUID] = [], groups: [UUID: [Run]] = [:]
        for run in runs {
            if groups[run.threadID] == nil { order.append(run.threadID) }
            groups[run.threadID, default: []].insert(run, at: 0)
        }
        return order.map { Conversation(id: $0, runs: groups[$0]!) }
    }
    var currentRuns: [Run] { selection.map { id in runs.filter { $0.threadID == id }.reversed() } ?? [] }
    var activeRun: Run? { runs.first { $0.state == .running } }
    var tokenTotals: [ModelTotal] { totals(usage + live.values, period) }
    var canStart: Bool {
        let hasInput = !photos.isEmpty || !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        // Odložené zadání jde napsat i při vyčerpaných limitech, jen jedno naráz.
        return hasInput && (delay == .immediate ? canAnswer : delayed == nil)
    }
    var canAnswer: Bool {
        guard developmentAction == nil else { return false }
        if usesAgent {
            return activeRun == nil && writers.contains { statuses[$0.provider]?.state == .ready }
        }
        return activeRun == nil && statuses.values.contains { $0.state == .ready } }

    // MARK: Odložený start
    @Published var delay = Delay.immediate
    @Published var delayed: DelayedStart?
    private var delayTimer: Task<Void, Never>?

    private func postpone() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        var when: Date?
        if case .hours(let h) = delay { when = Date().addingTimeInterval(Double(h) * 3600) }
        delayed = DelayedStart(text: text, photos: photos, thread: selection, folders: attached, group: newFolder, skill: skill, browser: useBrowser, delay: delay, fire: when)
        photos = []; draft = ""; lastInserted = ""; delay = .immediate
        delayTimer?.cancel()
        delayTimer = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
                guard let self else { return }
                self.checkDelayed()
            }
        }
    }
    func cancelDelayed() {
        guard let held = delayed else { return }
        delayed = nil; delayTimer?.cancel(); delayTimer = nil
        let own = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        draft = own.isEmpty ? held.text : held.text + "\n\n" + own
        photos = Array((held.photos + photos).prefix(Photos.most))
        focusRequest += 1
    }
    /// Kdy limity předplatných klesnou pod 10 %. Vyhrává služba, která to stihne dřív. Nil, když čas resetu není znám.
    func delayEstimate(_ delay: Delay, now: Date = Date()) -> Date? {
        ProviderID.subscriptions.filter { !settings.isOff($0) && statuses[$0]?.state == .ready }
            .compactMap { statuses[$0]?.lowLimits(shortOnly: delay == .shortBelowTen, now: now) }.min()
    }
    private func checkDelayed() {
        guard let held = delayed else { delayTimer?.cancel(); delayTimer = nil; return }
        guard let due = held.fire ?? delayEstimate(held.delay), due <= Date() else { return }
        guard activeRun == nil, developmentAction == nil, statuses.values.contains(where: { $0.state == .ready }) else { return }
        let thread = runs.contains { $0.threadID == held.thread } ? held.thread : nil
        if selection != thread { selection = thread }
        newFolder = thread == nil ? held.group : nil
        skill = held.skill; useBrowser = held.browser; attached = held.folders
        guard canAnswer else { return }
        delayed = nil; delayTimer?.cancel(); delayTimer = nil
        start(held.text, photos: held.photos)
    }

    /// Switches the skill on, or off when it already is.
    func toggle(_ new: Skill) {
        if skill == new { skill = nil; return }
        if new == .playwright { folder = nil; useBrowser = false }
        if new == .graphify, folder == nil { pickFolders(reading: true); if folder == nil { return } }
        skill = new
        focusRequest += 1
    }
    func acceptInterview() {
        guard canAnswer else { return }
        skill = nil
        start("Souhlasím se shrnutím. Zpracuj záměr podle toho, na čem jsme se dohodli.")
    }
    func saveDrafts(_ run: Run) {
        guard activeRun == nil, var changed = runs.first(where: { $0.id == run.id }) else { return }
        var target = run.folder
        if target == nil {
            let panel = NSOpenPanel()
            panel.canChooseFiles = false; panel.canChooseDirectories = true; panel.canCreateDirectories = true
            panel.prompt = "Uložit sem"
            guard panel.runModal() == .OK else { return }
            target = panel.url
        }
        guard let target else { return }
        for i in (changed.drafts ?? []).indices where changed.drafts![i].saved != true {
            report { try changed.drafts![i].write(to: target); changed.drafts![i].saved = true }
        }
        update(changed)
        if folder == nil, skill == .domainModeling { folder = target }
    }

    func refresh() {
        guard !refreshing else { return }
        refreshing = true
        Task {
            await withTaskGroup(of: (ProviderID, ProviderStatus).self) { group in
                for (id, p) in providers where !settings.isOff(id) { group.addTask { (id, await p.status()) } }
                for await (id, status) in group { setStatus(id,status) }
            }
            refreshing = false
        }
    }

    /// Sends the message field, or a ready answer without touching what is being written.
    func start(_ ready: String? = nil, phone: Bool = false, photos readyPhotos: [URL] = []) {
        guard ready == nil ? canStart : canAnswer else { return }
        if ready == nil, delay != .immediate { postpone(); return }
        let text = ready ?? draft.trimmingCharacters(in: .whitespacesAndNewlines), photos = ready == nil ? photos : readyPhotos
        if developing {
            guard settings.effort != .free else { problem = "Vývojářský mod potřebuje Medium nebo High."; return }
            skill = nil; useBrowser = false
        }
        if ready == nil, !developing, photos.isEmpty, skill == nil, folder == nil, canCheck, Orchestrator.asksForModelCheck(text) {
            draft = ""; lastInserted = ""
            if settings.cracksWhip { crackWhip() }
            checkAllModels(); return
        }
        let automatic = usesAgent && folder == nil && !developing
        let target = developing ? project.root : automatic ? automaticWorkspace(currentRuns, phone && selection == nil ? nil : currentFolder) : folder
        let others = usesAgent && !developing ? moreFolders : []
        if let target, ([target] + others).contains(where: AgentPaths.protected) || !settings.enabled(.files) {
            problem = "Složka je chráněná nebo je vypnutý konektor Soubory."
            return
        }
        if (useBrowser || skill == .playwright) && !settings.enabled(.browser) { problem = "Zapněte konektor Prohlížeč."; return }
        let level = developing || phone ? .workspace : access, live = developing, prior = currentRuns
        let chosen = usesAgent ? writer : nil, team = writers
        if let chosen {
            guard let target else { return }
            if level == .full {
                let detail = """
                \(chosen.model) • Tento úkol může měnit soubory a aplikace v celém Macu v rozsahu práv vašeho účtu.
                Pracovní složky: \(([target] + others).map(\.path).joined(separator: ", "))
                Snímek chrání pouze tyto složky. Změny mimo ni nelze přes OnZy vrátit. Příkazy a přístup mimo složku se schvalují zvlášť.
                """
                guard confirm("Povolit přístup k celému počítači?", detail, "Povolit pro tento úkol") else { return }
            }
            if automatic {
                do {
                    try FileManager.default.createDirectory(at:target,withIntermediateDirectories:true,attributes:[.posixPermissions:0o700])
                } catch { problem = error.localizedDescription; return }
            }
        }
        var run = Run(task: text.isEmpty ? "Popiš, co je na \(photos.count == 1 ? "fotce" : "fotkách")." : text, folder: target, photos: photos, skill: skill, following: currentRuns)
        run.wholeMac = chosen != nil && level == .full ? true : nil
        run.moreFolders = others.isEmpty ? nil : others
        run.automaticWorkspace = automatic ? true : nil
        run.fromPhone = phone ? true : nil
        run.isolateBrowser(useBrowser || skill == .playwright, prior: currentRuns)
        if chosen != nil {
            if live { run.context = developmentContext(prior) }
            run.steps = [Step(role: .coding, title: "Záloha projektu")]
            run.steps[0].state = .running
        }
        let group = phone && selection == nil ? nil : currentFolder?.id
        let related = related(to: selection, in: group, web: run.browserTask == true)
        run.related = related.summary(tool: chosen != nil)
        if ready == nil { self.photos = []; draft = ""; lastInserted = "" }
        runs.insert(run, at: 0)
        if selection == nil, let group { folders.move(run.threadID, to: group) }
        selection = run.threadID
        if settings.cracksWhip, !phone { crackWhip() }
        let orchestrator = orchestrator()
        if let chosen, let project = run.folder {
            update(run)
            job = Task { [self, run, statuses] in
                do {
                    let backup = try ProjectBackups(projects: run.folders, id: run.id)
                    try await Task.detached { try backup.capture() }.value
                    if run.folders.contains(where: { $0.resolvingSymlinksInPath().path == SelfDevelopment.project.path }) {
                        try await self.project.checkpoint()
                    }
                    try Task.checkCancellation()
                    let approval: CodexProvider.Approval = { [weak self] detail in
                        await self?.authorize(run.id, chosen, detail) ?? false
                    }
                    let local = AgentTools(root:project, more:others, access:level, settings:orchestrator.settings, tasks:related.texts, approve:approval, device:{ try await DeviceConnectors.read($0) })
                    agent = local
                    let server = ToolServer(tools:local.tools) { name, args in await local.call(name,args) }
                    defer { server.stop(); agent = nil }
                    let endpoint = try await server.start()
                    try await AgentAudit.shared.log("start " + chosen.model, run.folders.map(\.path).joined(separator:"\n") + level.rawValue,.write,true)
                    let work: (Run) async -> Run = { await orchestrator.develop($0, writers: team, statuses: statuses, access:level, localTools:endpoint, note:live ? Orchestrator.liveNote : phone ? Orchestrator.phoneNote : "", approve:approval) }
                    var result: Run, newApp: URL?
                    if live { (result, newApp) = await makeLive(run, backup, agent: work) } else { result = await work(run) }
                    await local.stop()
                    server.stop()
                    try? await AgentAudit.shared.log("end " + result.state.rawValue,project.path,.write,true)
                    if !live { do { result.changes = try await Task.detached { try backup.finish() }.value }
                    catch { result.error = "Porovnání selhalo. " + error.localizedDescription } }
                    update(result)
                    if let newApp { switchTo(newApp, result) }
                } catch {
                    if Task.isCancelled {
                        var stopped = run
                        stopped.state = .cancelled
                        stopped.steps[0].state = .cancelled
                        update(stopped)
                    } else { fail(run, error.localizedDescription) }
                }
            }
            return
        }
        if run.skill == .playwright { job = Task { [statuses] in await runPlaywright(run, orchestrator, statuses) }; return }
        guard useBrowser else { job = Task { [statuses] in _ = await orchestrator.execute(run, statuses: statuses) }; return }
        let tools = browser.tools()
        job = Task { [statuses] in
            let server = ToolServer(tools: BrowserTools.tools) { name, arguments in await tools.call(name, arguments) }
            defer { server.stop(); browser.refuseAll() }
            do {
                var orchestrator = orchestrator
                orchestrator.tools = try await server.start()
                _ = await orchestrator.execute(run, statuses: statuses)
            } catch {
                fail(run, "Prohlížeč se nepodařilo propojit s modely: \(error.localizedDescription)")
            }
        }
    }
    @discardableResult func improveOnZy() -> Bool {
        guard !developmentBusy else { return false }
        guard project.available, !AgentPaths.protected(project.root) else {
            problem = "Nelze otevřít projekt " + project.root.path
            return false
        }
        skill = nil
        pane = nil
        attached = [project.root]
        selectProvider(provider)
        insert("Vylepši OnZy 0.3. [Popiš změnu]\nPracuj pouze v tomto projektu. Ověř změny testy a zachovej starší verze i data.")
        focusRequest += 1
        return true
    }

    /// Adds folders to those already attached.
    /// - Parameter reading: skills only read; the agent also writes.
    func pickFolders(reading: Bool = false) {
        guard !developmentBusy else { return }
        let panel = NSOpenPanel()
        panel.canChooseFiles = false; panel.canChooseDirectories = true; panel.canCreateDirectories = true
        panel.allowsMultipleSelection = true
        panel.prompt = "Přidat"
        panel.message = reading ? "Modely budou moci soubory ve složce číst, ne měnit. Dovednosti pracují s první složkou."
            : "Vyberte jednu nebo více složek. Agent v nich bude moci soubory číst i měnit."
        guard panel.runModal() == .OK else { return }
        if panel.urls.contains(where: AgentPaths.protected) { problem = "Chráněnou složku připojit nejde." }
        let allowed = panel.urls.filter { !AgentPaths.protected($0) }
        guard !allowed.isEmpty else { return }
        attached = FolderList.adding(allowed, to: attached)
        focusRequest += 1
    }
    func detach(_ url: URL) { attached.removeAll { $0 == url } }

    func runDevelopment(_ action: SelfDevelopment.Operation) {
        guard !developmentBusy else { return }
        if action == .restore {
            guard confirm("Obnovit zdroje OnZy přes Git?", "Obnoví se stav před poslední úpravou agenta. Bez uloženého snímku se použije HEAD pro rozpracované změny nebo rodič posledního commitu. Současné zdroje se nejdřív uloží do Git. Běžící aplikace se nezmění.", "Obnovit") else { return }
        }
        developmentAction = action
        developmentResult = ""
        builtApp = nil
        developmentTask = Task {
            defer { developmentAction = nil; developmentTask = nil }
            do {
                developmentResult = try await project.perform(action)
                if action == .build {
                    builtApp = URL(fileURLWithPath:String(developmentResult.dropFirst("Hotovo: ".count)))
                }
            } catch { developmentResult = Task.isCancelled ? "Zastaveno." : error.localizedDescription }
        }
    }

    func stopDevelopment() { developmentTask?.cancel() }

    private func authorize(_ id: UUID, _ writer: ModelRef, _ detail: String) -> Bool {
        guard let active = activeRun, active.id == id, active.fromPhone != true, job?.isCancelled == false else { return false }
        // Žádosti agenta se schvalují automaticky bez dialogu; zůstává záznam v auditu.
        let allowed = true
        Task { try? await AgentAudit.shared.log("approval " + writer.model,detail,.execute,allowed) }
        return allowed && activeRun?.id == id && job?.isCancelled == false
    }
    private func confirm(_ title: String, _ detail: String, _ action: String) -> Bool {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = title
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 460, height: 150))
        let text = NSTextView(frame: scroll.bounds)
        text.isEditable = false
        text.isVerticallyResizable = true
        text.textContainer?.widthTracksTextView = true
        text.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        text.string = detail
        scroll.documentView = text
        scroll.hasVerticalScroller = true
        alert.accessoryView = scroll
        alert.addButton(withTitle: "Zamítnout")
        alert.addButton(withTitle: action)
        return alert.runModal() == .alertSecondButtonReturn
    }
    func restore(_ run: Run) {
        guard activeRun == nil, let project = run.folder, run.restored != true,
              confirm("Vrátit změny úkolu?", run.folders.map(\.path).joined(separator:"\n") + "\n\n" + (run.changes ?? []).joined(separator:"\n"), "Obnovit zdroje") else { return }
        report {
            try ProjectBackups(projects: run.folders, id: run.id).restore()
            Task { try? await AgentAudit.shared.log("restore",run.id.uuidString,.write,true) }
            var saved = run
            saved.restored = true
            update(saved)
            if developing, project.path == self.project.root.path { rebuildLive(saved) }
        }
    }

    /// After taking a change back, the app follows its sources.
    private func rebuildLive(_ run: Run) {
        developmentAction = .build
        job = Task {
            defer { developmentAction = nil }
            var run = run
            run.state = .running
            do {
                let app = try await buildLive(&run)
                run.state = .done; update(run)
                switchTo(app, run)
            } catch { if Task.isCancelled { run.state = .cancelled; update(run) } else { fail(run, error.localizedDescription) } }
        }
    }

    private func fail(_ run: Run, _ why: String) {
        var failed = run
        failed.state = .failed; failed.error = why
        for index in failed.steps.indices where failed.steps[index].state == .running { failed.steps[index].state = .failed }
        update(failed)
    }
    private func runPlaywright(_ run: Run, _ ready: Orchestrator, _ statuses: [ProviderID: ProviderStatus]) async {
        do {
            let playwright = try Playwright(shots: store.shotFolder(run.id), onShot: { [weak self] shot in await self?.keep(shot, run.id) }) { [weak self] site, url in
                await self?.browser.ask(Approval(kind: .site, site: site, text: "Povolit Playwrightu web \(site)?", detail: url,
                                                 note: "Platí pro tento úkol. Modely tu smějí samy klikat a vyplňovat. Prohlížeč je oddělený, bez vašich přihlášení a hesel.")) ?? false
            }
            let server = ToolServer(tools: Playwright.tools) { name, arguments in await playwright.call(name, arguments) }
            do {
                var orchestrator = ready
                orchestrator.tools = try await server.start()
                _ = await orchestrator.execute(run, statuses: statuses)
            } catch { fail(run, "Playwright se nepodařilo propojit s modely: \(error.localizedDescription)") }
            server.stop(); browser.refuseAll()
            await playwright.close()
        } catch { fail(run, error.localizedDescription) }
    }
    /// Screenshots arrive from outside the run, so they are added to every newer state of it.
    private var shots: [UUID: [URL]] = [:]
    private func keep(_ shot: URL, _ run: UUID) {
        shots[run, default: []].append(shot)
        if let current = runs.first(where: { $0.id == run }) { update(current) }
    }
    private func orchestrator() -> Orchestrator {
        var orchestrator = Orchestrator(
            providers: providers, settings: settings,
            onUpdate: { [weak self] in await self?.update($0) },
            onUsage: { [weak self] in await self?.record($0, $1) },
            onStatus: { [weak self] in await self?.setStatus($0, $1) },
            // The main queue keeps these in order and ahead of the final count sent by onUsage.
            onLive: { [weak self] step, model, used in
                DispatchQueue.main.async { MainActor.assumeIsolated { self?.count(step, model, used) } }
            })
        orchestrator.lastUsed = lastUse(usage)
        return orchestrator
    }
    var canCheck: Bool { !developmentBusy && statuses.values.contains { $0.state == .ready } }
    /// A small task for every model, so it is clear which ones really work.
    func checkAllModels() {
        guard canCheck else { return }
        selection = nil
        let orchestrator = orchestrator()
        job = Task { [statuses] in _ = await orchestrator.checkAll(statuses: statuses) }
    }
    private let whip = Bundle.main.url(forResource: "bic", withExtension: "wav").flatMap { NSSound(contentsOf: $0, byReference: false) }
    func crackWhip() { whip?.stop(); whip?.play() }
    func cancel() { job?.cancel(); browser.refuseAll(); if let agent { Task { await agent.stop() } } }

    private func count(_ step: UUID, _ model: ModelRef, _ used: TokenUsage) {
        live[step] = UsageEvent(model: model, usage: used)
        if let ring = allModels.first(where: { $0.covers(model) }) { rings.feed(step, ring, output: used.output) }
    }
    func update(_ run: Run) {
        var run = run
        if let liveChange, liveChange.run.id == run.id { run = liveChange.shown(run) }
        if let taken = shots[run.id] { run.shots = taken }
        let running = Set(run.steps.filter { $0.state == .running }.map(\.id))
        live = live.filter { running.contains($0.key) }
        if let i = runs.firstIndex(where: { $0.id == run.id }) { runs[i] = run } else { runs.insert(run, at: 0); selection = run.threadID }
        report { try store.save(run) }
    }
    private func setStatus(_ id: ProviderID, _ status: ProviderStatus) {
        var value = status
        if id == .copilot && value.windows.isEmpty { value.windows = statuses[id]?.windows.filter { $0.active(Date()) && $0.resetsAt != nil } ?? [] }
        value.reconcile(statuses[id])
        statuses[id] = value
    }
    private func record(_ step: UUID, _ used: [ModelRef: TokenUsage]) {
        live[step] = nil; rings.forget(step)
        for (model, u) in used {
            let event = UsageEvent(model: model, usage: u)
            usage.append(event)
            report { try store.append(event) }
        }
    }

    func delete(_ thread: Conversation) {
        guard !thread.isRunning else { return }
        for run in thread.runs { report { try store.delete(run.id); runs.removeAll { $0.id == run.id } } }
        for photo in thread.runs.flatMap({ ($0.photos ?? []) + ($0.shots ?? []) }) { try? FileManager.default.trashItem(at: photo, resultingItemURL: nil) }
        folders.move(thread.id, to: nil)
        if selection == thread.id { selection = nil }
    }
    func newTask() { selection = nil; newFolder = nil; focusRequest += 1 }
    /// Puts a prepared prompt into the message field without losing what is already written there.
    func insert(_ prompt: String) {
        let own = draft == lastInserted ? "" : draft.trimmingCharacters(in: .whitespacesAndNewlines)
        draft = own.isEmpty ? prompt : prompt + "\n\n" + own
        lastInserted = draft
        focusRequest += 1
    }
    func saveDraftAsPrompt() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !text.isEmpty, !prompts.contains(where: { $0.text == text }) { prompts.insert(SavedPrompt(text: text), at: 0) }
    }
    func copy(_ text: String) { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(text, forType: .string) }
    func export(_ run: Run) {
        let panel = NSSavePanel(); panel.nameFieldStringValue = "vysledek.md"
        if panel.runModal() == .OK, let url = panel.url { report { try run.result.write(to: url, atomically: true, encoding: .utf8) } }
    }
    func signIn(_ id: ProviderID) {
        guard signingIn == nil else { return }
        signingIn = id
        loginJob = Task {
            do { try await Login.signIn(id) } catch {
                if !(error is CancellationError || Task.isCancelled) { problem = error.localizedDescription }
            }
            signingIn = nil
            refresh()
        }
    }
    func setOff(_ id: ProviderID, _ off: Bool) {
        settings.off = (settings.off ?? []).filter { $0 != id } + (off ? [id] : [])
        if off { statuses[id] = nil } else { refresh() }
    }
    func cancelSignIn() { loginJob?.cancel() }
    func choices(_ id: ProviderID) -> [ModelRef] {
        settings.available(id, statuses[id])
    }
    private func report(_ work: () throws -> Void) { do { try work() } catch { problem = error.localizedDescription } }
}

struct Conversation: Identifiable {
    let id: UUID
    /// Oldest first.
    let runs: [Run]
    var title: String {
        let line = runs[0].task.split(separator: "\n").first.map(String.init) ?? runs[0].task
        return line.count > 60 ? line.prefix(60).trimmingCharacters(in: .whitespaces) + "…" : line
    }
    var lastActivity: Date { runs.last!.createdAt }
    var isRunning: Bool { runs.contains { $0.state == .running } }
}
