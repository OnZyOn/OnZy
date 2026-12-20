import Foundation

/// Runs the provider's own browser login. Google, e-mail and the rest are offered by the provider's page;
/// the app never sees a password or a token.
public enum Login {
    static func command(_ id: ProviderID) -> (tool: String, arguments: [String]) {
        switch id {
        case .claude: ("claude", ["auth", "login", "--claudeai"])
        case .chatgpt: ("codex", ["login"])
        case .gemini: ("agy", ["login"])
        case .copilot: ("copilot", ["login", "--web-flow"])
        case .local: ("ollama", ["--version"])
        }
    }
    public static func signIn(_ id: ProviderID) async throws {
        let (tool, arguments) = command(id)
        guard let exe = Tools.find(tool) else { throw ProviderError("Oficiální nástroj \(tool) není nainstalovaný.") }
        // Input stays open: the tool waits until the browser reports back.
        let out = try await ProcessRunner(exe, arguments, cwd: Tools.emptyFolder, environment: id == .copilot ? CopilotProvider.environment : [:]).run(input: nil, timeout: 600)
        try Task.checkCancellation()
        guard out.status == 0 else {
            let log = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            throw ProviderError(log.isEmpty ? "Přihlášení se nedokončilo." : String(log.suffix(300)))
        }
    }
}
