import OnZyBrowser
import OnZyCore
import SwiftUI
import UniformTypeIdentifiers

struct MainView: View {
    @ObservedObject var model: AppModel
    var body: some View {
        NavigationSplitView {
            Sidebar(model: model).navigationSplitViewColumnWidth(min: 230, ideal: 250, max: 340)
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
        .navigationTitle(model.threads.first { $0.id == model.selection }?.title ?? "OnZy 0.1")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Toggle(isOn: $model.keepAwake) { Label("Nevypínat Mac", systemImage: model.keepAwake ? "cup.and.saucer.fill" : "cup.and.saucer") }
                    .toggleStyle(.button)
                    .help(model.keepAwake ? "Mac se sám neuspí. Klepnutím to vypnete." : "Klepnutím zabráníte, aby se Mac sám uspal")
                    .accessibilityValue(model.keepAwake ? "zapnuto" : "vypnuto")
            }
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
    @Environment(\.colorScheme) private var scheme
    private var groups: [(name: String, threads: [Conversation])] {
        let calendar = Calendar.current
        let sorted = Dictionary(grouping: model.threads) { t in
            calendar.isDateInToday(t.lastActivity) ? 0 : calendar.isDateInYesterday(t.lastActivity) ? 1 : 2
        }
        return ["Dnes", "Včera", "Starší"].enumerated().compactMap { i, name in sorted[i].map { (name, $0) } }
    }
    var body: some View {
        List(selection: $model.selection) {
            ForEach(groups, id: \.name) { group in
                Section(group.name) {
                    ForEach(group.threads) { thread in
                        HStack(spacing: 8) {
                            Text(thread.title).lineLimit(1)
                            Spacer(minLength: 0)
                            if thread.isRunning { ProgressView().controlSize(.small).accessibilityLabel("Běží") }
                            else if thread.runs.last?.state == .failed {
                                Image(systemName: "exclamationmark.triangle").foregroundStyle(.red).accessibilityLabel("Selhalo")
                            }
                        }
                        .padding(.vertical, 3).help(thread.title)
                        .contextMenu { Button("Přesunout do koše", role: .destructive) { model.delete(thread) }.disabled(thread.isRunning) }
                    }
                }
            }
        }
        .scrollContentBackground(.hidden)
        .background(Theme.side)
        .safeAreaInset(edge: .top, spacing: 0) {
            Button { model.newTask() } label: {
                Label("Nový úkol", systemImage: "square.and.pencil").frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 10).padding(.vertical, 8)
                    .background(model.selection == nil ? Theme.raised : .clear, in: RoundedRectangle(cornerRadius: 8)).contentShape(Rectangle())
            }
            .buttonStyle(.plain).padding(.horizontal, 10).padding(.vertical, 6).background(Theme.side)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) { footer }
    }

    /// Always visible: each subscription's tightest limit and the tokens of every model used in the period.
    private var footer: some View {
        let rows = modelRows(ProviderID.allCases.flatMap(model.choices), model.tokenTotals)
        let sum = rows.reduce(0) { $0 + $1.usage.total }
        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Menu {
                    Picker("Období", selection: $model.period) { ForEach(UsagePeriod.allCases) { Text($0.name).tag($0) } }.pickerStyle(.inline)
                } label: { Text(model.period.name) }
                    .menuStyle(.borderlessButton).fixedSize().help("Období pro počítání tokenů")
                Spacer(minLength: 0)
                SettingsLink { Image(systemName: "gearshape") }.buttonStyle(.borderless).help("Nastavení").accessibilityLabel("Nastavení")
            }
            Button { model.showUsage.toggle() } label: {
                VStack(alignment: .leading, spacing: 14) {
                    ForEach(ProviderID.subscriptions) { id in
                        VStack(spacing: 5) {
                            limit(id).padding(.bottom, 2)
                            ForEach(rows.filter { $0.model.provider == id }) { tokens($0, of: sum) }
                        }
                    }
                    let free = ProviderID.free.filter { !model.settings.isOff($0) }
                    if !free.isEmpty {
                        VStack(spacing: 5) {
                            HStack { Text("Zdarma").fontWeight(.medium); Spacer() }.font(.callout)
                            ForEach(rows.filter { $0.model.provider.isFree }) { tokens($0, of: sum) }
                            ForEach(free.filter { model.statuses[$0]?.state != .ready }) { id in
                                HStack { Text(id.name); Spacer(); Text(stateText(id)) }.font(.caption).foregroundStyle(.secondary).padding(.leading, 14)
                            }
                        }
                    }
                    HStack { Text("Tokeny celkem"); Spacer(); TokenCount(value: sum, estimated: !model.live.isEmpty) }.font(.callout.weight(.medium))
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).help("Všechny limity a podrobnosti")
            .popover(isPresented: $model.showUsage, arrowEdge: .trailing) { UsagePanel(model: model).frame(width: 310, height: 560) }
        }
        .padding(14).background(Theme.side).overlay(alignment: .top) { Rectangle().fill(Theme.line).frame(height: 1) }
    }
    private func tokens(_ row: ModelTotal, of sum: Int) -> some View {
        let working = model.workingModels.contains { $0.covers(row.model) }
        let share = Int((Double(row.usage.total) / Double(max(sum, 1)) * 100).rounded())
        return HStack(spacing: 6) {
            Circle().fill(model.color(row.model, dark: scheme == .dark)).frame(width: working ? 8 : 6, height: working ? 8 : 6).frame(width: 8)
            Text(row.model.label).lineLimit(1)
            Spacer(minLength: 4)
            TokenCount(value: row.usage.total, estimated: model.live.values.contains { $0.model == row.model })
            Text(row.usage.total > 0 ? "\(share) %" : "").monospacedDigit().foregroundStyle(.secondary).frame(width: 34, alignment: .trailing)
        }
        .font(.caption).foregroundStyle(row.usage.total > 0 ? .primary : .secondary)
        .accessibilityElement(children: .combine).accessibilityHint(working ? "Právě pracuje" : "Počet tokenů a podíl na všech tokenech")
    }
    private func stateText(_ id: ProviderID) -> String {
        switch model.statuses[id]?.state {
        case .ready: "připraveno"
        case .checking, nil: "zjišťuji…"
        case .notInstalled, .signedOut: "připojit"
        case .failed: "chyba"
        }
    }
    private func limit(_ id: ProviderID) -> some View {
        let status = model.statuses[id]
        let top = status?.windows.filter { $0.modelFamily == nil }.max { $0.usedPercent < $1.usedPercent }
        let text = status?.state == .ready ? top.map { "\($0.title) \(Int($0.usedPercent.rounded())) %" } ?? "připraveno" : stateText(id)
        return VStack(spacing: 4) {
            HStack { Text(id.name).fontWeight(.medium); Spacer(); Text(text).foregroundStyle(.secondary).monospacedDigit() }.font(.callout)
            Meter(value: (top?.usedPercent ?? 0) / 100, color: id.color)
        }
        .accessibilityElement(children: .combine)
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
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 132, height: 132).padding(.bottom, 10).accessibilityHidden(true)
                Text("Co dnes uděláme?").font(.system(size: 30, weight: .medium)).padding(.bottom, 6)
                Text("Úkol si rozdělí vaše modely. Nejlepší model výsledek zkontroluje.").foregroundStyle(.secondary)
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
            TextField("Zadání", text: $model.draft, prompt: Text(model.selection == nil ? model.skill?.placeholder ?? "Napište, co potřebujete" : "Navažte další zprávou"), axis: .vertical)
                .textFieldStyle(.plain).labelsHidden().font(.system(size: 15)).lineLimit(1...10).focused($focused)
                .onKeyPress(keys: [.return]) { press in
                    if press.modifiers.contains(.shift) {
                        NSApp.sendAction(#selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)), to: nil, from: nil)
                    } else { model.start() }
                    return .handled
                }
            HStack(spacing: 10) {
                Menu {
                    Button { model.pickPhotos() } label: { Label("Přidat fotky…", systemImage: "photo") }
                    Button { model.pickFolder() } label: { Label("Přidat složku ke čtení…", systemImage: "folder") }
                    Divider()
                    ForEach(Skill.allCases) { skill in
                        Toggle(isOn: Binding(get: { model.skill == skill }, set: { _ in model.toggle(skill) })) { Label(skill.name, systemImage: skill.icon) }
                    }
                } label: { Image(systemName: "plus").font(.system(size: 15)).frame(width: 28, height: 28).contentShape(Circle()) }
                    .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                    .help("Přidat fotky, složku nebo dovednost").accessibilityLabel("Přidat fotky, složku nebo dovednost")
                if let skill = model.skill {
                    HStack(spacing: 6) {
                        Image(systemName: skill.icon); Text(skill.name).lineLimit(1)
                        Button { model.skill = nil } label: { Image(systemName: "xmark") }.buttonStyle(.plain).accessibilityLabel("Vypnout \(skill.name)")
                    }
                    .font(.callout).padding(.horizontal, 10).padding(.vertical, 5).background(Theme.canvas, in: Capsule()).help(skill.hint)
                }
                if let folder = model.folder {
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
                Spacer()
                if model.pane != .prompts {
                    if let caption = voice.caption { Text(caption).font(.callout).foregroundStyle(.secondary).lineLimit(1) }
                    if voice.state != .idle { Button("Zrušit") { voice.cancel() }.buttonStyle(.borderless) }
                    RingButton(model: model, voice: voice, size: 44).padding(.vertical, -6)
                }
                if model.activeRun != nil, model.activeRun?.threadID != model.selection {
                    Text("Běží jiný úkol").font(.callout).foregroundStyle(.secondary)
                }
                if let active = model.activeRun, active.threadID == model.selection {
                    round("stop.fill", "Zastavit", enabled: true) { model.cancel() }
                } else {
                    round("arrow.up", "Odeslat", enabled: model.canStart) { model.start() }
                }
            }
        }
        .padding(.leading, 16).padding([.trailing, .bottom], 10).padding(.top, 14)
        .background(Theme.raised, in: RoundedRectangle(cornerRadius: 22))
        .overlay(RoundedRectangle(cornerRadius: 22).stroke(focused ? Color.secondary.opacity(0.6) : Theme.line))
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
                if showSteps {
                    VStack(spacing: 0) { ForEach(run.steps) { StepRow(model: model, step: $0) } }
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.line))
                }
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
