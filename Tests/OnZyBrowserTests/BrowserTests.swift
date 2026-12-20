import Foundation
import Testing
import WebKit
@testable import OnZyBrowser
@testable import OnZyCore

@MainActor final class Asked { var items: [Approval] = []; var answer = true; var during: (() async -> Void)? }

@MainActor func page(_ html: String, _ asked: Asked, url: String = "https://shop.example/") async -> (BrowserTab, BrowserTools) {
    let tab = BrowserTab(store: .nonPersistent())
    tab.web.loadHTMLString(html, baseURL: URL(string: url)!)
    await tab.settle()
    return (tab, BrowserTools(tab: { tab }) { a in asked.items.append(a); await asked.during?(); return asked.answer })
}
func ref(_ text: String, _ name: String) -> Int {
    let line = text.split(separator: "\n").first { $0.hasPrefix("[") && $0.contains("\"\(name)\"") } ?? "[0]"
    return Int(line.dropFirst().prefix { $0 != "]" })!
}

@MainActor @Suite(.serialized) struct BrowserTests {
    @Test func readingNeedsOneApprovalPerSite() async {
        let asked = Asked(), (_, tools) = await page("<h1>Ahoj</h1>", asked)
        #expect(await tools.call("browser_read", [:]).text.contains("Ahoj"))
        _ = await tools.call("browser_read", [:])
        #expect(asked.items.map(\.site) == ["shop.example"])
    }
    @Test func refusedSiteLeaksNothing() async {
        let asked = Asked(); asked.answer = false
        let (_, tools) = await page("<h1>Tajné</h1>", asked)
        let r = await tools.call("browser_read", [:])
        #expect(r.isError && !r.text.contains("Tajné"))
    }
    @Test func passwordsStayHiddenEvenWhenShown() async throws {
        let asked = Asked(), (tab, tools) = await page("<input name=login aria-label=Jméno><input id=p type=password aria-label=Heslo>", asked)
        #expect(await tab.fill(Login(user: "eva", password: "tajne123"), for: "shop.example"))
        _ = try await tab.web.evaluateJavaScript("document.getElementById('p').type = 'text'; 1")
        let r = await tools.call("browser_read", [:])
        #expect(r.text.contains("eva") && !r.text.contains("tajne123"))
        #expect(await tools.call("browser_type", ["ref": ref(r.text, "Heslo"), "text": "x"]).isError)
        #expect(asked.items.count == 1)
    }
    @Test func loginGoesOnlyToItsOwnSite() async {
        let (tab, _) = await page("<input type=password>", Asked(), url: "https://shop.example.evil.test/")
        #expect(await tab.fill(Login(user: "eva", password: "x"), for: "shop.example") == false)
    }
    @Test func clicksAndTypingAskEachTime() async throws {
        let asked = Asked(), (tab, tools) = await page("<input aria-label=Hledat id=q><button onclick=\"document.title='klik'\">Koupit</button>", asked)
        var r = await tools.call("browser_read", [:])
        r = await tools.call("browser_type", ["ref": ref(r.text, "Hledat"), "text": "židle"])
        #expect(try await tab.web.evaluateJavaScript("document.getElementById('q').value") as? String == "židle")
        r = await tools.call("browser_click", ["ref": ref(r.text, "Koupit")])
        #expect(r.text.contains("Titulek: klik"))
        #expect(asked.items.map(\.kind) == [.site, .action, .action] && asked.items[1].detail == "židle")
        asked.answer = false
        #expect(await tools.call("browser_click", ["ref": ref(r.text, "Koupit")]).isError)
    }
    @Test func approvalIsVoidWhenTheButtonChanges() async throws {
        let asked = Asked(), (tab, tools) = await page("<button id=b onclick=\"document.title='klik'\">Zrušit</button>", asked)
        let r = await tools.call("browser_read", [:])
        asked.during = { _ = try? await tab.web.evaluateJavaScript("document.getElementById('b').innerText = 'Zaplatit'; 1") }
        #expect(await tools.call("browser_click", ["ref": ref(r.text, "Zrušit")]).isError)
        #expect(tab.web.title != "klik")
    }
    @Test func pageCannotReachTheHelper() async throws {
        let (tab, _) = await page("<p>x</p>", Asked())
        #expect(try await tab.web.evaluateJavaScript("typeof window.onzy + typeof (window.webkit?.messageHandlers?.onzyLogin)") as? String == "undefinedundefined")
    }
    @Test func addresses() {
        #expect(BrowserTab.address("seznam.cz")?.absoluteString == "https://seznam.cz")
        #expect(BrowserTab.address("jak na to")?.host() == "duckduckgo.com")
        #expect(BrowserTab.address("javascript:alert(1)")?.host() == "duckduckgo.com")
        #expect(BrowserTab.site(URL(string: "https://www.Seznam.cz/a")!) == "seznam.cz" && BrowserTab.site(URL(string: "file:///etc/hosts")!) == nil)
    }
}

@Test func toolServerNeedsTokenAndRunsTools() async throws {
    let server = ToolServer(tools: BrowserTools.tools) { name, args in ToolResult("\(name) \(args["url"] ?? "")") }
    let access = try await server.start(); defer { server.stop() }
    func post(_ body: String, token: String) async throws -> (Int, String) {
        var r = URLRequest(url: URL(string: access.url)!); r.httpMethod = "POST"; r.httpBody = Data(body.utf8)
        r.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let (d, response) = try await URLSession.shared.data(for: r)
        return ((response as! HTTPURLResponse).statusCode, String(decoding: d, as: UTF8.self))
    }
    #expect(try await post(#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, token: "x").0 == 401)
    #expect(try await post(#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, token: access.token).1.contains("browser_open"))
    #expect(try await post(#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, token: access.token).0 == 202)
    #expect(try await post(#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"browser_open","arguments":{"url":"u"}}}"#, token: access.token).1.contains("browser_open u"))
}
