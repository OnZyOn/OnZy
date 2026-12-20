import OnZyBrowser
import SwiftUI
import WebKit

struct BrowserPanel: View {
    @ObservedObject var app: AppModel
    @ObservedObject var browser: BrowserModel
    var body: some View {
        VStack(spacing: 0) {
            if browser.tabs.count > 1 {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 4) { ForEach(browser.tabs) { TabChip(browser: browser, tab: $0) } }.padding(.horizontal, 10).padding(.top, 8)
                }
            }
            if let tab = browser.tab { TabView(browser: browser, tab: tab).id(tab.id) } else {
                VStack(spacing: 12) {
                    Image(systemName: "globe").font(.system(size: 34)).foregroundStyle(.secondary)
                    Text("Otevřete stránku, nebo nechte modely, ať ji najdou samy.").foregroundStyle(.secondary).multilineTextAlignment(.center)
                    Button("Nový panel") { browser.open() }
                }
                .padding(30).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(Theme.side)
        .alert("Prohlížeč", isPresented: Binding(get: { browser.problem != nil }, set: { if !$0 { browser.problem = nil } })) { Button("OK") {} } message: { Text(browser.problem ?? "") }
    }
}

private struct TabChip: View {
    @ObservedObject var browser: BrowserModel
    @ObservedObject var tab: BrowserTab
    var body: some View {
        HStack(spacing: 6) {
            Button { browser.selected = tab.id } label: { Text(tab.title).lineLimit(1).frame(maxWidth: 140) }
            Button { browser.close(tab) } label: { Image(systemName: "xmark").font(.caption2) }.accessibilityLabel("Zavřít panel \(tab.title)")
        }
        .buttonStyle(.plain).font(.callout).padding(.horizontal, 10).padding(.vertical, 5)
        .background(browser.selected == tab.id ? Theme.raised : .clear, in: RoundedRectangle(cornerRadius: 7))
    }
}

private struct TabView: View {
    @ObservedObject var browser: BrowserModel
    @ObservedObject var tab: BrowserTab
    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                icon("chevron.left", "Zpět") { tab.web.goBack() }.disabled(!tab.canGoBack)
                icon("chevron.right", "Vpřed") { tab.web.goForward() }.disabled(!tab.canGoForward)
                icon(tab.loading ? "xmark" : "arrow.clockwise", tab.loading ? "Zastavit načítání" : "Načíst znovu") {
                    if tab.loading { tab.web.stopLoading() } else { tab.web.reload() }
                }
                TextField("Adresa", text: $tab.address, prompt: Text("Adresa nebo hledání"))
                    .textFieldStyle(.plain).labelsHidden().padding(.horizontal, 12).padding(.vertical, 6)
                    .background(Theme.raised, in: RoundedRectangle(cornerRadius: 9))
                    .onSubmit { if let url = BrowserTab.address(tab.address) { tab.load(url) } }
                keys
                icon("plus", "Nový panel") { browser.open() }
            }
            .padding(10)
            if tab.loading { ProgressView().progressViewStyle(.linear).controlSize(.mini).padding(.horizontal, 10) }
            if let (host, login) = tab.offered, !browser.passwords.has(login, host: host) {
                bar("Uložit přihlášení \(login.user) pro \(host) do Klíčenky?") {
                    Button("Uložit") { browser.save(tab) }
                    Button("Ne") { tab.offered = nil }
                }
            }
            if let notice = tab.notice { bar(notice) { Button("Zavřít") { tab.notice = nil } } }
            WebArea(web: tab.web)
        }
    }
    private var keys: some View {
        Menu {
            if let host = tab.host {
                let users = browser.passwords.users(for: host)
                ForEach(users, id: \.self) { user in Button("Vyplnit \(user)") { browser.fill(user, tab) } }
                if users.isEmpty { Text("Pro \(host) není v OnZy uložené heslo") } else {
                    Menu("Smazat uložené") { ForEach(users, id: \.self) { user in Button(user, role: .destructive) { browser.forget(user, host) } } }
                }
                Divider()
            }
            Button("Otevřít aplikaci Hesla") { browser.openPasswordsApp() }
        } label: { Image(systemName: "key") }
            .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize().help("Hesla").accessibilityLabel("Hesla")
    }
    private func icon(_ name: String, _ label: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: name).frame(width: 18, height: 18).contentShape(Rectangle()) }
            .buttonStyle(.borderless).help(label).accessibilityLabel(label)
    }
    private func bar(_ text: String, @ViewBuilder _ buttons: () -> some View) -> some View {
        HStack { Text(text).font(.callout).lineLimit(3); Spacer(); buttons() }.padding(10).background(Theme.raised)
    }
}

private struct WebArea: NSViewRepresentable {
    let web: WKWebView
    func makeNSView(context: Context) -> WKWebView { web }
    func updateNSView(_ view: WKWebView, context: Context) {}
}

/// Shown above the message field, so it is visible whatever the right column shows.
struct ApprovalCard: View {
    @ObservedObject var browser: BrowserModel
    var body: some View {
        if let question = browser.questions.first {
            let site = question.approval.kind == .site
            VStack(alignment: .leading, spacing: 8) {
                Label(question.approval.text, systemImage: site ? "globe" : "cursorarrow.click").font(.headline)
                if !question.approval.detail.isEmpty {
                    ScrollView { Text(question.approval.detail).font(.callout).foregroundStyle(.secondary).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }
                        .frame(maxHeight: 90).fixedSize(horizontal: false, vertical: true)
                }
                Text(question.approval.note ?? (site ? "Platí pro tento úkol. Modely uvidí i to, co na webu vidíte po přihlášení." : "Na webu \(question.approval.site). Platí jen pro tuto akci."))
                    .font(.caption).foregroundStyle(.secondary)
                HStack {
                    Spacer()
                    Button("Nepovolit") { browser.answer(question, false) }
                    Button("Povolit") { browser.answer(question, true) }.buttonStyle(.borderedProminent)
                }
            }
            .padding(14).background(Theme.raised, in: RoundedRectangle(cornerRadius: 16))
            .overlay(RoundedRectangle(cornerRadius: 16).stroke(Theme.line)).id(question.id)
        }
    }
}
