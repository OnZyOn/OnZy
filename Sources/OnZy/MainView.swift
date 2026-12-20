import OnZyBrowser
import OnZyCore
import SwiftUI
import UniformTypeIdentifiers

struct MainView: View {
    @ObservedObject var model: AppModel
    var body: some View {
        NavigationSplitView {
            Sidebar(model: model).navigationSplitViewColumnWidth(min: 230, ideal: 276, max: 340)
        } detail: {
            // Not .inspector: on macOS 27 its scroll content is drawn lower than its click targets.
            GeometryReader { area in
                HStack(spacing: 0) {
                    ChatView(model: model).background(Theme.canvas)
                    if let pane = model.pane {
                        Rectangle().fill(Theme.line).frame(width: 1)
                        switch pane {
                        case .prompts: PromptPanel(model: model).frame(width: 260)
                        case .browser: BrowserPanel(app: model, browser: model.browser).frame(width: max(400, area.size.width * 0.55))
                        }
                    }
                }
            }
        }
        .task {
            await Task.detached { try? ProjectBackup.prune() }.value
            while !Task.isCancelled {
                do { try await Task.sleep(for:.seconds(300)) } catch { break }
                if model.activeRun == nil { model.refresh() }
            }
        }
        .navigationTitle(model.threads.first { $0.id == model.selection }?.title ?? "OnZy 0.3")
        .navigationSubtitle(model.currentFolder?.name ?? "")
        .alert(model.naming.map { if case .rename = $0 { "Přejmenovat složku" } else { "Nová složka" } } ?? "", isPresented: Binding(get: { model.naming != nil }, set: { if !$0 { model.naming = nil } })) {
            TextField("Název složky", text: $model.folderName)
            Button("Uložit") { model.finishNaming() }
            Button("Zrušit", role: .cancel) { model.naming = nil }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Toggle(isOn: $model.keepAwake) { Label("Nevypínat Mac", systemImage: model.keepAwake ? "cup.and.saucer.fill" : "cup.and.saucer") }
                    .toggleStyle(.button)
                    .help(model.keepAwake ? "Mac se sám neuspí. Klepnutím to vypnete." : "Klepnutím zabráníte, aby se Mac sám uspal")
                    .accessibilityValue(model.keepAwake ? "zapnuto" : "vypnuto")
            }
            ToolbarItem(placement: .primaryAction) {
                Toggle(isOn: Binding(get: { model.developing }, set: { model.setDeveloping($0) })) { Label("Vývojářský mod", systemImage: model.developing ? "hammer.fill" : "hammer") }
                    .toggleStyle(.button).tint(.orange).disabled(model.developmentBusy)
                    .help(model.developing ? "Co napíšete, změní přímo OnZy. Klepnutím to vypnete." : "Zapnout vývojářský mod: co napíšete, změní přímo OnZy")
                    .accessibilityValue(model.developing ? "zapnuto" : "vypnuto")
            }
            ToolbarItem(placement: .primaryAction) { PhoneButton(model: model, phone: model.phone) }
            ToolbarItem(placement: .primaryAction) {
                Button { model.pane = model.pane == .browser ? nil : .browser } label: { Label("Prohlížeč", systemImage: "globe") }
                    .help(model.pane == .browser ? "Skrýt prohlížeč" : "Zobrazit prohlížeč")
            }
            ToolbarItem(placement: .primaryAction) {
                Button { model.pane = model.pane == .prompts ? nil : .prompts } label: { Label("Prompty", systemImage: "text.badge.star") }
                    .help(model.pane == .prompts ? "Skrýt prompty" : "Zobrazit prompty")
            }
        }
        .alert("Něco se nepovedlo", isPresented: Binding(get: { model.problem != nil }, set: { if !$0 { model.problem = nil } })) {
            Button("OK") {}
        } message: { Text(model.problem ?? "") }
    }
}

struct Sidebar: View {
    @ObservedObject var model: AppModel
    private var found: [Conversation] {
        model.threads.filter { model.search.isEmpty || $0.runs.contains { $0.task.localizedCaseInsensitiveContains(model.search) } }
    }
    private func groups(_ threads: [Conversation]) -> [(name: String, threads: [Conversation])] {
        let calendar = Calendar.current
        let sorted = Dictionary(grouping: threads) { t in
            calendar.isDateInToday(t.lastActivity) ? 0 : calendar.isDateInYesterday(t.lastActivity) ? 1 : 2
        }
        return ["Dnes", "Včera", "Starší"].enumerated().compactMap { i, name in sorted[i].map { (name, $0) } }
    }
    var body: some View {
        VStack(spacing: 0) {
            history.frame(minHeight: 140)
            SidebarUsage(model: model).layoutPriority(1)
        }
        .background(Theme.side)
    }

    private var history: some View {
        let found = found, placed = Set(model.folders.flatMap(\.threads)), searching = !model.search.isEmpty
        return List(selection: $model.selection) {
            Section("Složky") {
                ForEach(model.folders) { folder in
                    let inside = found.filter { folder.threads.contains($0.id) }, open = searching || !folder.collapsed
                    if !searching || !inside.isEmpty {
                        FolderRow(model: model, folder: folder, count: inside.count, open: open)
                            .modifier(TaskDrop(model: model, folder: folder.id))
                            .listRowBackground(highlight(folder.id)).selectionDisabled()
                        if open { ForEach(inside) { row($0, in: folder.id).padding(.leading, 20) } }
                    }
                }
                if model.folders.isEmpty {
                    Button { model.askNewFolder() } label: { Label("Vytvořit první složku", systemImage: "folder.badge.plus").foregroundStyle(.secondary) }
                        .buttonStyle(.plain).selectionDisabled()
                }
            }
            if !model.folders.isEmpty, !searching {
                Label("Mimo složky", systemImage: "tray").font(.caption).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                    .help("Přetažením sem úkol ze složky vyjmete")
                    .modifier(TaskDrop(model: model, folder: nil)).listRowBackground(highlight(nil)).selectionDisabled()
            }
            ForEach(groups(found.filter { !placed.contains($0.id) }), id: \.name) { group in
                Section(group.name) { ForEach(group.threads) { row($0, in: nil) } }
            }
        }
        .scrollContentBackground(.hidden)
        .background(Theme.side)
        .safeAreaInset(edge: .top, spacing: 0) {
            VStack(spacing: 4) {
                TextField("Hledat v historii", text: $model.search).textFieldStyle(.roundedBorder).padding(.top, 8).padding(.horizontal, 12)
                HStack(spacing: 2) {
                Button { model.newTask() } label: {
                    Label("Nový úkol", systemImage: "square.and.pencil").frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 10).padding(.vertical, 8)
                        .background(model.selection == nil && model.newFolder == nil ? Theme.raised : .clear, in: RoundedRectangle(cornerRadius: 8)).contentShape(Rectangle())
                }
                .buttonStyle(.plain).padding(.leading, 10).padding(.vertical, 6)
                Button { model.askNewFolder() } label: { Image(systemName: "folder.badge.plus").frame(width: 32, height: 32).contentShape(Rectangle()) }
                    .buttonStyle(.plain).padding(.trailing, 8).help("Nová složka").accessibilityLabel("Nová složka")
                }.background(Theme.side)
            }
        }
    }
    @ViewBuilder private func highlight(_ folder: UUID?) -> some View {
        if model.dropTarget == .some(folder) { RoundedRectangle(cornerRadius: 6).fill(Color.accentColor.opacity(0.3)).padding(.horizontal, 8) } else { Color.clear }
    }
    private func row(_ thread: Conversation, in folder: UUID?) -> some View {
        HStack(spacing: 8) {
            Text(thread.title).lineLimit(1)
            Spacer(minLength: 0)
            if thread.isRunning { ProgressView().controlSize(.small).accessibilityLabel("Běží") }
            else if thread.runs.last?.state == .failed {
                Image(systemName: "exclamationmark.triangle").foregroundStyle(.red).accessibilityLabel("Selhalo")
            }
        }
        .padding(.vertical, 3).contentShape(Rectangle()).help(thread.title)
        .draggable(AppModel.dragText(thread.id)) { Label(thread.title, systemImage: "text.bubble").lineLimit(1).padding(8) }
        .modifier(TaskDrop(model: model, folder: folder))
        .contextMenu {
            Menu("Přesunout do složky") {
                ForEach(model.folders.filter { $0.id != folder }) { target in Button(target.name) { model.move(thread.id, to: target.id) } }
                Divider()
                Button("Nová složka…") { model.askNewFolder(for: thread.id) }
            }
            if folder != nil { Button("Vyjmout ze složky") { model.move(thread.id, to: nil) } }
            Divider()
            Button("Přesunout do koše", role: .destructive) { model.delete(thread) }.disabled(thread.isRunning)
        }
    }
}

/// Digits roll to the new value. "~" marks an estimate while the model is still writing.
struct TokenCount: View {
    let value: Int, estimated: Bool
    var body: some View {
        Text((estimated ? "~" : "") + value.grouped).monospacedDigit()
            .contentTransition(.numericText(value: Double(value))).animation(.snappy(duration: 0.25), value: value)
    }
}

struct ChatView: View {
    @ObservedObject var model: AppModel
    var body: some View {
        let runs = model.currentRuns
        VStack(spacing: 0) {
            if runs.isEmpty {
                Spacer()
                Welcome(model: model)
                Spacer()
            } else {
                GeometryReader { area in ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 36) {
                            ForEach(runs) { run in
                                // Room below the newest message lets it sit at the top while the answer arrives.
                                RunView(model: model, run: run)
                                    .frame(minHeight: runs.count > 1 && run.id == runs.last?.id ? area.size.height - 48 : nil, alignment: .top)
                                    .id(run.id)
                            }
                        }
                        .frame(maxWidth: Theme.column).padding(.horizontal, 28).padding(.vertical, 24).frame(maxWidth: .infinity)
                    }
                    .onChange(of: runs.last?.id, initial: true) { _, id in if runs.count > 1 { proxy.scrollTo(id, anchor: .top) } }
                } }
                .id(model.selection)
            }
            ApprovalCard(browser: model.browser).frame(maxWidth: Theme.column + 32).padding(.horizontal, 12)
            Composer(model: model, voice: model.voice).frame(maxWidth: Theme.column + 32).padding(.horizontal, 12).padding(.bottom, 16).padding(.top, 8)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .dropDestination(for: URL.self) { files, _ in
            let pictures = files.filter { UTType(filenameExtension: $0.pathExtension)?.conforms(to: .image) == true }
            model.addPhotos(pictures)
            return !pictures.isEmpty
        }
    }
}

struct Composer: View {
    @ObservedObject var model: AppModel
    @ObservedObject var voice: Voice
    @FocusState private var focused: Bool
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let current = model.activeRun, let ref = current.steps.first?.pinned, let path = current.folder {
                Label((current.wholeMac == true ? "Celý počítač • " : "Úpravy projektu • ") + ref.model + " • " + path.lastPathComponent, systemImage: "hammer.fill")
                    .foregroundStyle(.orange).font(.callout).help(path.path)
            }
            if model.developing, model.activeRun == nil {
                Label("Vývojářský mod • Co napíšete, změní přímo OnZy", systemImage: "hammer.fill").foregroundStyle(.orange).font(.callout)
                    .help("Po změně proběhnou testy a sestavení. Pak se OnZy samo znovu otevře.")
            }
            if model.selection == nil, let folder = model.currentFolder {
                HStack(spacing: 6) {
                    Image(systemName: "folder.fill").foregroundStyle(Color.accentColor)
                    Text("Nový úkol ve složce \(folder.name)").lineLimit(1)
                    Button { model.newFolder = nil } label: { Image(systemName: "xmark") }.buttonStyle(.plain).accessibilityLabel("Vytvořit mimo složku")
                }.font(.callout).help("Modely uvidí ostatní úkoly v této složce")
            }
            WorkspaceControls(model: model)
            if !model.photos.isEmpty {
                HStack(spacing: 8) {
                    ForEach(model.photos, id: \.self) { photo in
                        Thumbnail(photo: photo, side: 64).overlay(alignment: .topTrailing) {
                            Button { model.photos.removeAll { $0 == photo } } label: { Image(systemName: "xmark.circle.fill").symbolRenderingMode(.palette).foregroundStyle(.white, .black.opacity(0.7)) }
                                .buttonStyle(.plain).padding(3).accessibilityLabel("Odebrat fotku")
                        }
                    }
                }
            }
            TextField("Zadání", text: $model.draft, prompt: Text(model.developing ? "Popište, co se má v OnZy změnit" : model.selection == nil ? model.skill?.placeholder ?? "Napište, co potřebujete" : "Navažte další zprávou"), axis: .vertical)
                .textFieldStyle(.plain).labelsHidden().font(.system(size: 15)).lineLimit(1...10).focused($focused)
                .onKeyPress(keys: [.return]) { press in
                    if press.modifiers.contains(.shift) {
                        NSApp.sendAction(#selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)), to: nil, from: nil)
                    } else { model.start() }
                    return .handled
                }
            HStack(spacing: 10) {
                Button { model.pickPhotos() } label: { Image(systemName: "photo") }.buttonStyle(.plain).help("Fotografie")
                if !model.developing {
                Button { model.pickFolders(reading: model.skill != nil) } label: { Image(systemName: "folder") }.buttonStyle(.plain).help(model.folder == nil ? "Vybrat složky" : "Přidat další složky").accessibilityLabel("Složky")
                Menu {
                    ForEach(Skill.allCases) { skill in
                        Toggle(isOn: Binding(get: { model.skill == skill }, set: { _ in model.toggle(skill) })) { Label(skill.name, systemImage: skill.icon) }
                    }
                } label: { Image(systemName: "wand.and.stars").font(.system(size: 15)).frame(width: 28, height: 28).contentShape(Circle()) }
                    .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                    .help("Dovednosti").accessibilityLabel("Dovednosti")
                if let skill = model.skill {
                    HStack(spacing: 6) {
                        Image(systemName: skill.icon); Text(skill.name).lineLimit(1)
                        Button { model.skill = nil } label: { Image(systemName: "xmark") }.buttonStyle(.plain).accessibilityLabel("Vypnout \(skill.name)")
                    }
                    .font(.callout).padding(.horizontal, 10).padding(.vertical, 5).background(Theme.canvas, in: Capsule()).help(skill.hint)
                }
                if model.moreFolders.isEmpty == false { FoldersMenu(model: model) } else if let folder = model.folder {
                    HStack(spacing: 6) {
                        Image(systemName: "folder"); Text(folder.lastPathComponent).lineLimit(1)
                        Button { model.folder = nil } label: { Image(systemName: "xmark") }.buttonStyle(.plain).accessibilityLabel("Odebrat složku")
                    }
                    .font(.callout).padding(.horizontal, 10).padding(.vertical, 5).background(Theme.canvas, in: Capsule()).help(folder.path)
                }
                Button { model.useBrowser.toggle() } label: {
                    HStack(spacing: 6) { Image(systemName: "globe"); if model.useBrowser { Text("Prohlížeč") } }
                        .font(.callout).padding(.horizontal, model.useBrowser ? 10 : 6).padding(.vertical, 5)
                        .background(model.useBrowser ? Theme.canvas : .clear, in: Capsule()).contentShape(Capsule())
                }
                .buttonStyle(.plain).help(model.useBrowser ? "Modely smějí používat prohlížeč" : "Dovolit modelům prohlížeč")
                .accessibilityLabel("Prohlížeč pro modely").accessibilityValue(model.useBrowser ? "zapnuto" : "vypnuto")
                }
                Spacer()
                Group {
                    if let caption = voice.caption { Text(caption).font(.callout).foregroundStyle(.secondary).lineLimit(1) }
                    if voice.state != .idle { Button("Zrušit") { voice.cancel() }.buttonStyle(.borderless) }
                    Button { voice.tap(model) } label: {
                        Image(systemName: voice.state == .idle ? "mic" : "waveform.circle.fill")
                            .font(.title3).foregroundStyle(voice.state == .idle ? Color.primary : Color.red)
                    }.buttonStyle(.plain).help("Diktovat bez odeslání").accessibilityLabel("Mikrofon")
                }
                if model.activeRun != nil, model.activeRun?.threadID != model.selection {
                    Text("Běží jiný úkol").font(.callout).foregroundStyle(.secondary)
                }
                if let active = model.activeRun, active.threadID == model.selection {
                    Button("Zastavit",systemImage:"stop.fill") { model.cancel() }.tint(.red).help("Zastavit (⌘.)")
                } else {
                    round("arrow.up", "Odeslat", enabled: model.canStart) { model.start() }
                }
            }
        }
        .padding(.leading, 16).padding([.trailing, .bottom], 10).padding(.top, 14)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 22))
        .shadow(color: .black.opacity(0.06), radius: 12, y: 4)
        .overlay(RoundedRectangle(cornerRadius: 22).stroke(focused ? Color.accentColor.opacity(0.5) : Theme.line))
        .onAppear { focused = true }
        .onChange(of: model.focusRequest) { focused = true; selectPlaceholder() }
    }
    private func round(_ icon: String, _ name: String, enabled: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon).font(.system(size: 14, weight: .bold)).foregroundStyle(Theme.onInk)
                .frame(width: 32, height: 32).background(Theme.ink.opacity(enabled ? 1 : 0.3), in: Circle())
        }
        .buttonStyle(.plain).disabled(!enabled).help(name).accessibilityLabel(name)
    }
    /// Selects the first [placeholder] of a prepared prompt, so typing replaces it.
    private func selectPlaceholder() {
        DispatchQueue.main.async {
            guard let editor = NSApp.keyWindow?.firstResponder as? NSTextView else { return }
            let range = (editor.string as NSString).range(of: "\\[[^\\]]+\\]", options: .regularExpression)
            if range.location != NSNotFound { editor.setSelectedRange(range) }
        }
    }
}

struct Thumbnail: View {
    let photo: URL, side: CGFloat
    var body: some View {
        AsyncImage(url: photo) { $0.resizable().scaledToFill() } placeholder: { Theme.line }
            .frame(width: side, height: side).clipShape(RoundedRectangle(cornerRadius: 10)).accessibilityLabel("Fotka")
    }
}

struct RunView: View {
    @ObservedObject var model: AppModel
    let run: Run
    private var showSteps: Bool { run.state == .running || run.state == .failed || model.openSteps.contains(run.id) }
    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            if let photos = run.photos {
                HStack(spacing: 8) {
                    Spacer(minLength: 0)
                    ForEach(photos, id: \.self) { photo in
                        Button { NSWorkspace.shared.open(photo) } label: { Thumbnail(photo: photo, side: photos.count > 3 ? 80 : 130) }.buttonStyle(.plain).help("Otevřít fotku")
                    }
                }
                .padding(.bottom, -8)
            }
            HStack {
                Spacer(minLength: 80)
                Text(run.task).font(.system(size: 14)).lineSpacing(3).textSelection(.enabled)
                    .padding(.horizontal, 16).padding(.vertical, 11).background(Theme.raised, in: RoundedRectangle(cornerRadius: 18))
            }
            VStack(alignment: .leading, spacing: 10) {
                Button { toggle() } label: {
                    HStack(spacing: 10) {
                        Authorship(steps: run.steps).frame(width: 90)
                        Text(summary).font(.callout).foregroundStyle(.secondary)
                        Image(systemName: showSteps ? "chevron.down" : "chevron.right").font(.caption).foregroundStyle(.tertiary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain).disabled(run.state == .running).help("Kdo na odpovědi pracoval")
                if run.state == .running {
                    if run.steps.count > 1 {
                        ProgressView(value: Double(run.steps.filter { $0.state == .done }.count), total: Double(run.steps.count))
                    } else { ProgressView().progressViewStyle(.linear) }
                }
                if showSteps {
                    VStack(spacing: 0) { ForEach(run.steps) { StepRow(model: model, step: $0) } }
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.line))
                }
            }
            if run.wholeMac == true {
                Label("Celý počítač • Přehled a obnova zahrnují jen pracovní složku.",systemImage:"desktopcomputer")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if let changes = run.changes {
                DisclosureGroup("Změny v projektu (\(changes.count))") {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(run.folders.map(\.path).joined(separator: "\n")).foregroundStyle(.secondary)
                        Text(changes.joined(separator: "\n")).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
                        if run.restored == true { Label("Zdroje obnoveny", systemImage: "checkmark.circle") }
                        else if !changes.isEmpty { Button("Vrátit změny…") { model.restore(run) }.disabled(model.activeRun != nil) }
                    }.frame(maxWidth: .infinity, alignment: .leading)
                }.padding(12).background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
            }
            if let error = run.error { Label(error, systemImage: "exclamationmark.triangle").foregroundStyle(.red).textSelection(.enabled) }
            if run.state == .cancelled { Text("Úkol byl zastaven. Hotové kroky zůstaly uložené.").foregroundStyle(.secondary) }
            if !run.result.isEmpty {
                MarkdownText(run.result).font(.system(size: 14))
                if let shots = run.shots, !shots.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(shots, id: \.self) { shot in
                                Button { NSWorkspace.shared.open(shot) } label: { Thumbnail(photo: shot, side: 130) }.buttonStyle(.plain).help("Otevřít snímek")
                            }
                        }
                    }
                }
                if let drafts = run.drafts { DraftsView(model: model, run: run, drafts: drafts) }
                if run.skill?.isInterview == true, run.id == model.currentRuns.last?.id { InterviewReplies(model: model, run: run) }
                HStack(spacing: 14) {
                    Button { model.copy(run.result) } label: { Label("Kopírovat", systemImage: "doc.on.doc") }
                    Button { model.export(run) } label: { Label("Uložit…", systemImage: "square.and.arrow.down") }
                    if let map = run.map {
                        Button { MapWindow.show(map, title: run.folder?.lastPathComponent ?? "složka") } label: { Label("Zobrazit mapu", systemImage: "point.3.connected.trianglepath.dotted") }
                    }
                    if !run.reviewNotes.isEmpty {
                        Button { flip(reviewID) } label: {
                            Label(model.openSteps.contains(reviewID) ? "Skrýt kontrolu" : "Zkontroloval \(run.steps.last?.model?.label ?? "model")", systemImage: "checkmark.seal")
                        }
                    }
                }
                .buttonStyle(.borderless).font(.callout).foregroundStyle(.secondary)
                if model.openSteps.contains(reviewID) {
                    MarkdownText(run.reviewNotes).padding(14).background(Theme.raised, in: RoundedRectangle(cornerRadius: 12))
                }
            }
        }
    }
    private var reviewID: UUID { run.steps.last?.id ?? run.id }
    private func toggle() { flip(run.id) }
    private func flip(_ id: UUID) { if model.openSteps.remove(id) == nil { model.openSteps.insert(id) } }
    private var summary: String {
        if run.state == .running { return run.steps.first { $0.state == .running }.map { "\($0.title)…" } ?? "Připravuji…" }
        var names: [String] = []
        for name in run.steps.compactMap({ $0.model?.label }) where !names.contains(name) { names.append(name) }
        return "\(names.formatted(.list(type: .and).locale(Locale(identifier: "cs_CZ")))), \(run.usage.total.grouped) tokenů"
    }
}

/// How much of the answer each provider wrote, measured by output tokens.
struct Authorship: View {
    let steps: [Step]
    var body: some View {
        let parts = ProviderID.allCases.map { id in (id, steps.filter { $0.model?.provider == id }.reduce(0) { $0 + $1.usage.output }) }.filter { $0.1 > 0 }
        let total = parts.reduce(0) { $0 + $1.1 }
        GeometryReader { g in
            HStack(spacing: 2) {
                if parts.isEmpty { Capsule().fill(Theme.line) }
                ForEach(parts, id: \.0) { id, n in
                    Capsule().fill(id.color).frame(width: max(5, (g.size.width - CGFloat(parts.count - 1) * 2 - 5) * CGFloat(n) / CGFloat(max(total, 1))))
                }
            }
        }
        .frame(height: 5)
        .accessibilityLabel(parts.map { "\($0.0.name) \($0.1 * 100 / max(total, 1)) %" }.joined(separator: ", "))
    }
}
