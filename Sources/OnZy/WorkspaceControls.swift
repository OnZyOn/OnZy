import SwiftUI
import OnZyCore

struct WorkspaceControls: View {
    @ObservedObject var model: AppModel
    var body: some View {
        HStack(spacing: 12) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 12) {
                    PriorityPicker(model:model)
                    if model.usesAgent && model.statuses[model.provider]?.state != .ready {
                        Text("Připojte " + model.provider.name).foregroundStyle(.secondary)
                    }
                    EffortPicker(model:model)
                }.padding(.vertical, 2)
            }
            DelayControl(model: model)
        }.controlSize(.small).font(.callout)
    }
}

struct Welcome: View {
    @ObservedObject var model: AppModel
    var body: some View {
        VStack(spacing: 18) {
            Image(nsImage: NSImage(named:"OnZy-logo") ?? NSApp.applicationIconImage)
                .resizable().interpolation(.high).scaledToFit().frame(width:88,height:88)
                .shadow(color:.black.opacity(0.13),radius:7,y:3).accessibilityLabel("OnZy")
            Text(model.developing ? "Co v OnZy změníme?" : "Co dnes uděláme?").font(.system(size: 30, weight: .semibold, design: .rounded))
            if !model.developing { VStack(spacing: 8) {
                action("Zkontrolovat projekt", "folder.badge.gearshape", .blue) {
                    model.pickFolders()
                    if model.folder != nil { model.insert("Projdi projekt a doporuč konkrétní zlepšení.") }
                }
                action("Upřesnit zadání", "bubble.left.and.bubble.right", .purple) {
                    model.skill = .grilling
                    model.focusRequest += 1
                }
                action("Vylepšit OnZy", "hammer", .orange) { model.improveOnZy() }
            }.frame(maxWidth: 310).padding(.horizontal) }
        }
    }
    private func action(_ title: String, _ symbol: String, _ color: Color, _ work: @escaping () -> Void) -> some View {
        Button(action: work) {
            HStack(spacing: 12) {
                Image(systemName: symbol).foregroundStyle(color).frame(width: 22)
                Text(title).fontWeight(.medium)
                Spacer()
                Image(systemName: "chevron.right").font(.caption).foregroundStyle(.tertiary)
            }.padding(12).background(.regularMaterial, in: RoundedRectangle(cornerRadius: 13)).contentShape(Rectangle())
        }.buttonStyle(.plain)
    }
}

/// Who does the final check (and the agent's work). When its limit runs out, the other one takes over by itself.
struct PriorityPicker: View {
    @ObservedObject var model: AppModel
    var body: some View {
        let priority = model.provider
        let other: ProviderID = priority == .claude ? .chatgpt : .claude
        HStack {
            Picker("Kontrola",selection:Binding(get:{ priority },set:{ model.selectProvider($0) })) {
                ForEach(ProviderID.subscriptions) { Text($0.name).tag($0) }
            }.labelsHidden().pickerStyle(.segmented).fixedSize()
                .help("Kdo dělá závěrečnou kontrolu. Když mu dojde limit, přepne se automaticky na druhého.")
            if model.statuses[priority]?.paused() == true {
                Text(model.statuses[other]?.paused() == true ? "Oba vyčerpané" : "→ " + other.name).foregroundStyle(.orange)
            }
        }
    }
}

struct EffortPicker: View {
    @ObservedObject var model: AppModel
    var body: some View {
        Picker("Effort",selection:Binding(get:{ model.settings.effort ?? .medium },set:{ model.settings.effort = $0 })) {
            ForEach(Effort.allCases,id:\.self) { Text($0.rawValue).tag($0) }
        }.pickerStyle(.segmented).fixedSize()
    }
}

struct ProviderBars: View {
    @ObservedObject var model: AppModel
    let id: ProviderID
    var sidebar = false
    var body: some View {
        TimelineView(.periodic(from:.now,by:30)) { tick in
            let windows = model.statuses[id]?.windows.filter { $0.period != nil && $0.active(tick.date) && $0.usedPercent.isFinite } ?? []
            let paused = model.statuses[id]?.paused(tick.date) == true
            let ready = model.statuses[id]?.state == .ready
            VStack(alignment: .leading, spacing: sidebar ? 2 : 4) {
                if !sidebar || paused || !ready {
                    HStack {
                        if !sidebar || id == .gemini || id == .copilot {
                            Text(id.name).fontWeight(.semibold)
                            Spacer()
                        }
                        if paused { Text("Pozastaveno").foregroundStyle(.orange) }
                        else if sidebar, model.statuses[id]?.state == .signedOut { Text("Přihlásit").foregroundStyle(Color.accentColor) }
                        else if !ready { Text(model.refreshing ? "Zjišťuji…" : "Nepřipojeno").foregroundStyle(.secondary) }
                    }.font(sidebar ? .caption : .callout)
                }
                if id == .local {
                    if !sidebar || ready { Text("Bez limitu").foregroundStyle(.secondary) }
                } else if windows.isEmpty {
                    if !sidebar || ready { Text(prefix + "Údaj o limitu není k dispozici").foregroundStyle(.secondary) }
                } else {
                    ForEach(["5h","7d"],id:\.self) { period in
                        let list = windows.filter { $0.period == period }
                        if !sidebar && list.isEmpty { Text(period + "  Údaj o limitu není k dispozici").foregroundStyle(.secondary) }
                        ForEach(list) { window in
                            HStack(spacing:5) {
                                Text(prefix + period + (window.modelFamily.map { " " + $0 } ?? ""))
                                Meter(value: min(1,max(0,window.usedPercent/100)), color:window.usedPercent >= 95 ? .red : id.color)
                                Text(window.usedPercent.formatted(.number.precision(.fractionLength(0...1))) + "%")
                                if let date = window.resetsAt {
                                    Text(remaining(date,tick.date)).foregroundStyle(.secondary).help(date.formatted())
                                } else { Text("—").help("Čas resetu není k dispozici") }
                            }.monospacedDigit().lineLimit(1)
                        }
                    }
                }
            }.font(.caption)
        }
    }
    private var prefix: String {
        sidebar && (id == .gemini || id == .copilot) ? id.name + " " : ""
    }
    private func remaining(_ end: Date, _ now: Date) -> String {
        let minutes = max(0,Int(ceil(end.timeIntervalSince(now)/60)))
        if minutes >= 1440 { return "\(minutes/1440)d \(minutes%1440/60)h" }
        return "\(minutes/60)h \(minutes%60)m"
    }
}

/// Several attached folders as one chip; the menu takes them away one by one.
struct FoldersMenu: View {
    @ObservedObject var model: AppModel
    private var title: String {
        let rest = model.moreFolders.count
        let word = rest > 4 ? "dalších" : "další"
        return "\(model.folder?.lastPathComponent ?? "") a \(rest) \(word)"
    }
    var body: some View {
        Menu { items } label: { chip }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
            .help(model.attached.map(\.path).joined(separator: "\n"))
            .accessibilityLabel("Připojené složky: \(title)")
    }
    @ViewBuilder private var items: some View {
        Section(model.skill == nil ? "Agent může číst i měnit" : "Dovednosti pracují jen s první složkou") {
            ForEach(model.attached, id: \.self) { url in
                Button { model.detach(url) } label: { Label("Odebrat \(name(url))", systemImage: "xmark") }
            }
        }
        Button { model.pickFolders(reading: model.skill != nil) } label: { Label("Přidat další…", systemImage: "folder.badge.plus") }
        Button("Odebrat všechny") { model.folder = nil }
    }
    private var chip: some View {
        HStack(spacing: 6) {
            Image(systemName: "folder")
            Text(title).lineLimit(1)
            Image(systemName: "chevron.down").font(.caption2)
        }
        .font(.callout).padding(.horizontal, 10).padding(.vertical, 5)
        .background(Theme.canvas, in: Capsule()).contentShape(Capsule())
    }
    private func name(_ url: URL) -> String {
        let all = model.attached
        return all.firstIndex(of: url).map { FolderList.labels(all)[$0] } ?? url.lastPathComponent
    }
}
