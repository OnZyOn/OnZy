import AppKit
import OnZyBrowser
import SwiftUI

@MainActor final class BrowserModel: ObservableObject {
    struct Question: Identifiable { let id = UUID(); let approval: Approval; let answer: CheckedContinuation<Bool, Never> }
    @Published var tabs: [BrowserTab] = []
    @Published var selected: UUID?
    @Published var questions: [Question] = []
    @Published var problem: String?
    let passwords = PasswordStore()

    var tab: BrowserTab? { tabs.first { $0.id == selected } }

    @discardableResult func open(_ request: URLRequest? = nil) -> BrowserTab {
        let tab = BrowserTab()
        tab.openTab = { [weak self] in self?.open($0) }
        tabs.append(tab); selected = tab.id
        if let request { tab.web.load(request) }
        return tab
    }
    func close(_ tab: BrowserTab) {
        guard let i = tabs.firstIndex(where: { $0.id == tab.id }) else { return }
        tab.web.stopLoading(); tabs.remove(at: i)
        if selected == tab.id { selected = tabs.indices.contains(i) ? tabs[i].id : tabs.last?.id }
    }

    /// Fresh for every task, so approvals never outlive it.
    func tools() -> BrowserTools {
        BrowserTools(tab: { [unowned self] in tab ?? open() }) { [weak self] in await self?.ask($0) ?? false }
    }
    func ask(_ approval: Approval) async -> Bool {
        if Task.isCancelled { return false }
        return await withCheckedContinuation { questions.append(Question(approval: approval, answer: $0)) }
    }
    func answer(_ question: Question, _ yes: Bool) {
        guard let i = questions.firstIndex(where: { $0.id == question.id }) else { return }
        questions.remove(at: i).answer.resume(returning: yes)
    }
    func refuseAll() { for q in questions { answer(q, false) } }

    func fill(_ user: String, _ tab: BrowserTab) {
        guard let host = tab.host else { return }
        Task {
            do {
                let login = try await passwords.unlock(host: host, user: user)
                if await !tab.fill(login, for: host) { problem = "Na stránce není přihlašovací pole, nebo není zabezpečená (https)." }
            } catch { problem = error.localizedDescription }
        }
    }
    func save(_ tab: BrowserTab) {
        guard let (host, login) = tab.offered else { return }
        tab.offered = nil
        do { try passwords.save(login, host: host) } catch { problem = error.localizedDescription }
    }
    func forget(_ user: String, _ host: String) { do { try passwords.delete(host: host, user: user) } catch { problem = error.localizedDescription } }
    func openPasswordsApp() {
        if let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Passwords") { NSWorkspace.shared.open(app) }
        else { problem = "Aplikace Hesla v tomto Macu není." }
    }
}
