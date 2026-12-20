import AppKit
import OnZyCore

enum DeviceConnectors {
    static func read(_ connector: Connector) async throws -> String {
        let script: String
        switch connector {
        case .apps:
            return await MainActor.run { NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular }.compactMap(\.localizedName).joined(separator:"\n") }
        case .screen:
            let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
            defer { try? FileManager.default.removeItem(at:file) }
            let out = try await ProcessRunner(URL(fileURLWithPath:"/usr/sbin/screencapture"),["-x","-m",file.path]).run(input:"",timeout:20)
            guard out.status == 0 else { throw ProviderError("Povolte záznam obrazovky v Nastavení systému.") }
            return await Photos.read(file)
        case .mail:
            script = """
            tell application "Mail"
                set n to count messages of inbox
                if n is 0 then return ""
                if n > 20 then set n to 20
                return subject of messages 1 thru n of inbox
            end tell
            """
        case .calendar:
            script = """
            set t to current date
            set output to {}
            tell application "Calendar"
                repeat with c in calendars
                    set output to output & (summary of (every event of c whose start date ≥ t and start date < (t + 7 * days)))
                end repeat
            end tell
            return output
            """
        case .reminders: script = #"tell application "Reminders" to get name of every reminder whose completed is false"#
        case .notes: script = #"tell application "Notes" to get name of every note"#
        default: throw ProviderError("Neznámý konektor.")
        }
        let out = try await ProcessRunner(URL(fileURLWithPath:"/usr/bin/osascript"),["-e",script]).run(input:"",timeout:60)
        guard out.status == 0 else { throw ProviderError(out.stderr) }
        return out.lines.joined(separator:"\n")
    }
}
