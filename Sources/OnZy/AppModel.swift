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
            voice.cancel()
            folder = currentRuns.last?.folder
            skill = currentRuns.last?.skill
            drafts[oldValue] = draft; draftPhotos[oldValue] = photos
            draft = drafts[selection] ?? ""; photos = draftPhotos[selection] ?? []
        }
    }
    /// Unsent text stays with its conversation.
    private var drafts: [UUID?: String] = [:]
    private var draftPhotos: [UUID?: [URL]] = [:]
    /// Photos waiting to be sent with the message.
    @Published var photos: [URL] = []
    private var pasteMonitor: Any?
    @Published var prompts: [SavedPrompt] { didSet { report { try store.save(prompts) } } }
    enum Pane { case prompts, browser }
    @Published var pane: Pane? = .prompts
    /// Off with every start, so a forgotten switch does not keep the Mac awake for days.
    @Published var keepAwake = false { didSet { awake.set(keepAwake) } }
    private let awake = KeepAwake()
    @Published var showUsage = false
    /// Bumped whenever the message field should take the keyboard.
    @Published var focusRequest = 0
    private var lastInserted = ""
    @Published var draft = ""
    /// Folder and browser exclude each other: a web page must never get a chance to ask for local files.
    @Published var folder: URL? { didSet { if folder != nil { useBrowser = false; if skill == .playwright { skill = nil } } else if skill == .graphify { skill = nil } } }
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

    init(store: Store = Store(), board: NSPasteboard = .general) {
        self.store = store; self.board = board
        runs = store.loadRuns(); prompts = store.loadPrompts(); usage = store.loadUsage(); settings = store.loadSettings()
        store.dropPhotos(except: runs)
        // The text field only pastes text, so pictures are picked up before the key reaches it.
        pasteMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            MainActor.assumeIsolated { self?.takesKey(event) == true } ? nil : event
        }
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
    var canStart: Bool { canAnswer && (!photos.isEmpty || !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) }
    var canAnswer: Bool { activeRun == nil && statuses.values.contains { $0.state == .ready } }

    /// Switches the skill on, or off when it already is.
    func toggle(_ new: Skill) {
        if skill == new { skill = nil; return }
        if new == .playwright { folder = nil; useBrowser = false }
        if new == .graphify, folder == nil { pickFolder(); if folder == nil { return } }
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
                for await (id, status) in group { statuses[id] = status }
            }
            refreshing = false
        }
    }

    /// Sends the message field, or a ready answer without touching what is being written.
    func start(_ ready: String? = nil) {
        guard ready == nil ? canStart : canAnswer else { return }
        let text = ready ?? draft.trimmingCharacters(in: .whitespacesAndNewlines), photos = ready == nil ? photos : []
        if ready == nil, photos.isEmpty, skill == nil, folder == nil, canCheck, Orchestrator.asksForModelCheck(text) {
            draft = ""; lastInserted = ""
            if settings.cracksWhip { crackWhip() }
            checkAllModels(); return
        }
        let run = Run(task: text.isEmpty ? "Popiš, co je na \(photos.count == 1 ? "fotce" : "fotkách")." : text, folder: folder, photos: photos, skill: skill, following: currentRuns)
        if ready == nil { self.photos = []; draft = ""; lastInserted = "" }
        runs.insert(run, at: 0); selection = run.threadID
        if settings.cracksWhip { crackWhip() }
        let orchestrator = orchestrator()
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
    private func fail(_ run: Run, _ why: String) {
        var failed = run
        failed.state = .failed; failed.error = why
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
    var canCheck: Bool { activeRun == nil && statuses.values.contains { $0.state == .ready } }
    /// A small task for every model, so it is clear which ones really work.
    func checkAllModels() {
        guard canCheck else { return }
        selection = nil
        let orchestrator = orchestrator()
        job = Task { [statuses] in _ = await orchestrator.checkAll(statuses: statuses) }
    }
    private let whip = Bundle.main.url(forResource: "bic", withExtension: "wav").flatMap { NSSound(contentsOf: $0, byReference: false) }
    func crackWhip() { whip?.stop(); whip?.play() }
    func cancel() { job?.cancel(); browser.refuseAll() }

    private func count(_ step: UUID, _ model: ModelRef, _ used: TokenUsage) {
        live[step] = UsageEvent(model: model, usage: used)
        if let ring = allModels.first(where: { $0.covers(model) }) { rings.feed(step, ring, output: used.output) }
    }
    private func update(_ run: Run) {
        var run = run
        if let taken = shots[run.id] { run.shots = taken }
        let running = Set(run.steps.filter { $0.state == .running }.map(\.id))
        live = live.filter { running.contains($0.key) }
        if let i = runs.firstIndex(where: { $0.id == run.id }) { runs[i] = run } else { runs.insert(run, at: 0); selection = run.threadID }
        report { try store.save(run) }
    }
    private func setStatus(_ id: ProviderID, _ status: ProviderStatus) { statuses[id] = status }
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
        if selection == thread.id { selection = nil }
    }
    func newTask() { selection = nil; focusRequest += 1 }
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
    func pickFolder() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false; panel.canChooseDirectories = true
        panel.message = "Modely budou moci soubory v této složce číst, ne měnit."
        if panel.runModal() == .OK { folder = panel.url }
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
