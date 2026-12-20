import OnZyCore
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

@main struct OnZyApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var model = AppModel()
    var body: some Scene {
        Window("OnZy 0.3", id: "main") {
            MainView(model: model).frame(minWidth: 1040, minHeight: 640).environment(\.locale, Locale(identifier: "cs_CZ"))
                .onAppear { model.voice.catchUp(); model.phone.begin() }
        }
        .defaultSize(width: 1240, height: 780)
        .commands {
            CommandGroup(replacing: .appInfo) {
                Button("O aplikaci OnZy 0.3") {
                    NSApp.orderFrontStandardAboutPanel(options:[.applicationName:"OnZy 0.3",.applicationVersion:"0.3"])
                }
            }
            CommandGroup(replacing: .newItem) { Button("Nový úkol") { model.newTask() }.keyboardShortcut("n") }
            CommandGroup(after: .appSettings) {
                Button("Zastavit") { model.cancel() }.keyboardShortcut(".",modifiers:.command).disabled(model.activeRun == nil)
            }
            CommandGroup(after: .toolbar) { Button("Obnovit limity") { model.refresh() }.keyboardShortcut("r") }
        }
        SwiftUI.Settings { SettingsView(model: model).environment(\.locale, Locale(identifier: "cs_CZ")) }
    }
}

extension ProviderID {
    var color: Color {
        switch self {
        case .claude: Color(red: 0.80, green: 0.42, blue: 0.28)
        case .chatgpt: Color(red: 0.13, green: 0.55, blue: 0.50)
        case .local: .green
        case .gemini: .blue
        case .copilot: .purple
        }
    }
    var tool: String {
        switch self { case .claude: "Claude Code"; case .chatgpt: "Codex"; case .gemini: "Antigravity"; case .copilot: "GitHub Copilot CLI"; case .local: "Ollama" }
    }
    var installCommand: String {
        switch self {
        case .claude: "curl -fsSL https://claude.ai/install.sh | bash"
        case .chatgpt: "npm install -g @openai/codex"
        case .gemini: "brew install --cask antigravity-cli"
        case .copilot: "npm install -g @github/copilot"
        case .local: "brew install --cask ollama-app"
        }
    }
    var signInTitle: String { self == .copilot ? "Přihlásit přes GitHub" : "Přihlásit přes Google" }
    /// What the user should know before a free service gets any text.
    var note: String {
        switch self {
        case .gemini: "Týdenní limit. Google smí zadání použít ke zlepšování služeb, dokud v Antigravity nevypnete Enable Telemetry."
        case .copilot: "Malý měsíční limit. GitHub smí zadání použít k trénování, dokud to nevypnete na github.com/settings/copilot."
        case .local: "Modely stažené v Ollamě. Nic neodchází z Macu a limit není."
        default: ""
        }
    }
}
extension Int { var grouped: String { formatted(.number.locale(Locale(identifier: "cs_CZ"))) } }
