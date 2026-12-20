import AppKit
import Combine
import WebKit

@MainActor public final class BrowserTab: NSObject, ObservableObject, Identifiable {
    public let id = UUID()
    public let web: WKWebView
    @Published public var title = "Nový panel"
    @Published public var url: URL? { didSet { address = url?.absoluteString ?? "" } }
    /// Text in the address bar.
    @Published public var address = ""
    @Published public var loading = false
    @Published public var canGoBack = false
    @Published public var canGoForward = false
    @Published public var notice: String?
    /// A login just typed by the person, waiting for "save?". Kept in memory only.
    @Published public var offered: (host: String, login: Login)?
    public var openTab: ((URLRequest) -> Void)?

    static let world = WKContentWorld.world(name: "onzy")
    private var watching: Set<AnyCancellable> = []

    public init(store: WKWebsiteDataStore? = nil) {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = store ?? .default()
        configuration.applicationNameForUserAgent = "Version/18.0 Safari/605.1.15 OnZy/1.0"
        configuration.userContentController.addUserScript(
            WKUserScript(source: PageScript.source, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: Self.world))
        web = WKWebView(frame: NSRect(x: 0, y: 0, width: 1000, height: 800), configuration: configuration)
        super.init()
        configuration.userContentController.add(WeakHandler(self), contentWorld: Self.world, name: "onzyLogin")
        web.navigationDelegate = self; web.uiDelegate = self
        web.allowsBackForwardNavigationGestures = true
        web.publisher(for: \.title).sink { [weak self] in self?.title = $0?.isEmpty == false ? $0! : "Nový panel" }.store(in: &watching)
        web.publisher(for: \.url).sink { [weak self] in self?.url = $0 }.store(in: &watching)
        web.publisher(for: \.isLoading).sink { [weak self] in self?.loading = $0 }.store(in: &watching)
        web.publisher(for: \.canGoBack).sink { [weak self] in self?.canGoBack = $0 }.store(in: &watching)
        web.publisher(for: \.canGoForward).sink { [weak self] in self?.canGoForward = $0 }.store(in: &watching)
    }
    public var host: String? { web.url.flatMap(Self.site) }
    /// "www.example.com" and "example.com" are one site; other subdomains are not.
    static func site(_ url: URL) -> String? {
        guard ["http", "https"].contains(url.scheme?.lowercased()), let host = url.host()?.lowercased(), !host.isEmpty else { return nil }
        return host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
    }
    public func load(_ url: URL) { notice = nil; web.load(URLRequest(url: url)) }

    /// Address bar input: an address, or a search.
    public static func address(_ text: String) -> URL? {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty else { return nil }
        if let url = URL(string: t), site(url) != nil { return url }
        if !t.contains(" "), t.contains(".") || t.hasPrefix("localhost"), let url = URL(string: (t.hasPrefix("localhost") ? "http://" : "https://") + t), site(url) != nil { return url }
        var search = URLComponents(string: "https://duckduckgo.com/")!
        search.queryItems = [URLQueryItem(name: "q", value: t)]
        return search.url
    }

    func script(_ body: String, _ arguments: [String: Any] = [:]) async throws -> Any? {
        try await web.callAsyncJavaScript(body, arguments: arguments, in: nil, contentWorld: Self.world)
    }
    /// Waits for the page to finish loading, at most 20 seconds.
    func settle() async {
        try? await Task.sleep(for: .milliseconds(250))
        for _ in 0..<200 where web.isLoading { try? await Task.sleep(for: .milliseconds(100)) }
        try? await Task.sleep(for: .milliseconds(350))
    }
    /// Fills a login the person has unlocked. The page must still be the one it was unlocked for.
    public func fill(_ login: Login, for host: String) async -> Bool {
        guard self.host == host, web.url?.scheme == "https" else { return false }
        return (try? await script("return window.onzy.fillLogin(user, password)", ["user": login.user, "password": login.password])) as? Bool ?? false
    }
}

/// WebKit keeps message handlers alive; this breaks the cycle.
private final class WeakHandler: NSObject, WKScriptMessageHandler {
    weak var tab: BrowserTab?
    init(_ tab: BrowserTab) { self.tab = tab }
    func userContentController(_ c: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let tab, message.frameInfo.isMainFrame, message.webView?.url?.scheme == "https", let host = tab.host,
              let body = message.body as? [String: String], let password = body["password"], !password.isEmpty else { return }
        tab.offered = (host, Login(user: body["user"] ?? "", password: password))
    }
}

extension BrowserTab: WKNavigationDelegate, WKUIDelegate {
    public func webView(_ w: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let scheme = action.request.url?.scheme?.lowercased() else { return .cancel }
        return ["http", "https", "about", "blob", "data"].contains(scheme) && !action.shouldPerformDownload ? .allow : .cancel
    }
    public func webView(_ w: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        if response.canShowMIMEType { return .allow }
        notice = "Tenhle soubor prohlížeč neumí zobrazit a stahování zatím nepodporuje."
        return .cancel
    }
    public func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError error: Error) {
        let e = error as NSError
        // Cancelled, or stopped by the policy above.
        if e.code != NSURLErrorCancelled, !(e.domain == "WebKitErrorDomain" && e.code == 102) { notice = error.localizedDescription }
    }
    public func webViewWebContentProcessDidTerminate(_ w: WKWebView) { notice = "Stránka přestala reagovat. Načtěte ji znovu." }

    public func webView(_ w: WKWebView, createWebViewWith c: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        if action.request.url.flatMap(Self.site) != nil { openTab?(action.request) }
        return nil
    }
    public func webView(_ w: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame: WKFrameInfo) async { _ = await dialog(message, cancel: false) }
    public func webView(_ w: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame: WKFrameInfo) async -> Bool { await dialog(message, cancel: true) }
    public func webView(_ w: WKWebView, runOpenPanelWith p: WKOpenPanelParameters, initiatedByFrame: WKFrameInfo) async -> [URL]? {
        let panel = NSOpenPanel(); panel.allowsMultipleSelection = p.allowsMultipleSelection; panel.canChooseDirectories = p.allowsDirectories
        return panel.runModal() == .OK ? panel.urls : nil
    }
    private func dialog(_ message: String, cancel: Bool) async -> Bool {
        guard let window = web.window else { return false }
        let alert = NSAlert(); alert.messageText = "Zpráva ze stránky \(host ?? "")"; alert.informativeText = String(message.prefix(1000))
        alert.addButton(withTitle: "OK"); if cancel { alert.addButton(withTitle: "Zrušit") }
        return await alert.beginSheetModal(for: window) == .alertFirstButtonReturn
    }
}
