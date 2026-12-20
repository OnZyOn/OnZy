import OnZyCore
import SwiftUI
import WebKit

extension Skill {
    var icon: String {
        switch self {
        case .grilling: "questionmark.bubble"
        case .domainModeling: "character.book.closed"
        case .graphify: "point.3.connected.trianglepath.dotted"
        case .playwright: "theatermasks"
        }
    }
    var hint: String {
        switch self {
        case .grilling: "Otázky, dokud záměr není jasný"
        case .domainModeling: "Slovník pojmů a rozhodnutí"
        case .graphify: "Mapa kódu ve složce, zdarma"
        case .playwright: "Zkoušení webů v odděleném Chromu"
        }
    }
    var placeholder: String {
        switch self {
        case .grilling: "Popište záměr nebo plán, který chcete prověřit"
        case .domainModeling: "Popište, čeho se projekt týká a jaké pojmy používá"
        case .graphify: "Zeptejte se na kód ve složce"
        case .playwright: "Napište adresu a co se má na webu vyzkoušet"
        }
    }
}

/// Quick answers for an interview; shown under its newest round.
struct InterviewReplies: View {
    @ObservedObject var model: AppModel
    let run: Run
    var body: some View {
        HStack(spacing: 10) {
            if run.finished == true {
                Button("Souhlasím, zpracujte to") { model.acceptInterview() }.buttonStyle(.borderedProminent)
                Text("Nebo napište, co ještě nesedí.").foregroundStyle(.secondary)
            } else {
                Button("Přijmout všechna doporučení") { model.start("Souhlasím se všemi doporučeními.") }
                Text("Nebo odpovězte podle čísel otázek.").foregroundStyle(.secondary)
            }
        }
        .font(.callout).disabled(!model.canAnswer)
    }
}

struct DraftsView: View {
    @ObservedObject var model: AppModel
    let run: Run, drafts: [Draft]
    var body: some View {
        let newest = model.currentRuns.last { $0.drafts != nil }?.id == run.id
        VStack(alignment: .leading, spacing: 0) {
            ForEach(drafts) { draft in
                let id = run.id.uuidString + draft.path, open = model.openDrafts.contains(id)
                VStack(alignment: .leading, spacing: 8) {
                    Button { if model.openDrafts.remove(id) == nil { model.openDrafts.insert(id) } } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "doc.text").foregroundStyle(.secondary)
                            Text(draft.path)
                            Spacer()
                            Text(draft.saved == true ? "Uloženo" : draft.base == nil ? "Nový soubor" : "Změna souboru").font(.callout).foregroundStyle(.secondary)
                            Image(systemName: open ? "chevron.down" : "chevron.right").font(.caption).foregroundStyle(.tertiary)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    if open { MarkdownText(draft.text).padding(.leading, 26) }
                }
                .padding(.horizontal, 12).padding(.vertical, 10)
            }
            if newest, drafts.contains(where: { $0.saved != true }) {
                Button(run.folder.map { "Uložit do složky \($0.lastPathComponent)" } ?? "Uložit do složky…") { model.saveDrafts(run) }
                    .disabled(model.activeRun != nil).padding(12)
            }
        }
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.line))
    }
}

/// Graphify's interactive map in its own window.
@MainActor enum MapWindow {
    private static var open: [URL: NSWindow] = [:]
    static func show(_ page: URL, title: String) {
        let window = open[page] ?? NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1100, height: 760), styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        let web = WKWebView(frame: .zero, configuration: configuration)
        web.loadFileURL(page, allowingReadAccessTo: page)
        window.contentView = web
        window.title = "Mapa: \(title)"
        if open[page] == nil { window.center(); open[page] = window }
        window.makeKeyAndOrderFront(nil)
    }
}
