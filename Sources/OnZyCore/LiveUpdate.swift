import Foundation

/// Swaps the running app for a freshly built one. A helper outside the app waits for it to quit, puts the new
/// version in place and opens it. When the new version does not report back, the previous one returns.
public struct LiveUpdate: Sendable {
    /// What the next start picks up where this one ended.
    public struct Resume: Codable, Sendable, Equatable {
        public var thread: UUID, run: UUID, draft: String, keepAwake: Bool
        public init(thread: UUID, run: UUID, draft: String, keepAwake: Bool) {
            self.thread = thread; self.run = run; self.draft = draft; self.keepAwake = keepAwake
        }
    }
    let app: URL, storage: URL
    var opener = "/usr/bin/open", patience = 40
    public init(app: URL, storage: URL) { self.app = app; self.storage = storage }

    var mark: URL { storage.appendingPathComponent("nova-verze.json") }
    private var failure: URL { storage.appendingPathComponent("nova-verze.json.failed") }
    /// Without the .app ending, so it does not show up among the apps.
    var previous: URL { storage.appendingPathComponent("Predchozi verze") }

    public var possible: Bool {
        app.pathExtension == "app" && FileManager.default.isWritableFile(atPath: app.deletingLastPathComponent().path)
    }

    private static let script = #"""
    pid=$1 app=$2 new=$3 old=$4 mark=$5 opener=$6 patience=$7
    for i in {1..240}; do kill -0 $pid 2>/dev/null || break; sleep 0.25; done
    kill -0 $pid 2>/dev/null && exit 1
    giveup() { /usr/bin/touch "$mark.failed"; "$opener" "$app"; exit 1 }
    /bin/rm -rf -- "$old" "$app.new"
    /usr/bin/ditto "$new" "$app.new" || { /bin/rm -rf -- "$app.new"; giveup }
    /bin/mv -- "$app" "$old" || { /bin/rm -rf -- "$app.new"; giveup }
    /bin/mv -- "$app.new" "$app" || { /bin/mv -- "$old" "$app"; giveup }
    "$opener" "$app"
    for i in {1..$((patience * 4))}; do
        [[ -e "$mark" ]] || { /bin/rm -rf -- "$new"; exit 0 }
        sleep 0.25
    done
    /usr/bin/pkill -9 -f "$app/Contents/MacOS/"
    /bin/rm -rf -- "$app" "$new"
    /bin/mv -- "$old" "$app"
    giveup
    """#

    /// Call right before quitting process `pid`.
    @discardableResult public func schedule(_ new: URL, resume: Resume, pid: Int32 = ProcessInfo.processInfo.processIdentifier) throws -> Process {
        guard possible else { throw ProviderError("OnZy nemůže nahradit sám sebe v " + app.path) }
        let own = Bundle(url: app)?.bundleIdentifier
        guard own != nil, Bundle(url: new)?.bundleIdentifier == own else { throw ProviderError("Nové sestavení má jiný identifikátor aplikace.") }
        try? FileManager.default.removeItem(at: failure)
        try JSONEncoder().encode(resume).write(to: mark, options: .atomic)
        let helper = Process()
        helper.executableURL = URL(fileURLWithPath: "/bin/zsh")
        helper.arguments = ["-f", "-c", Self.script, "onzy-update", "\(pid)", app.path, new.path, previous.path, mark.path, opener, "\(patience)"]
        helper.currentDirectoryURL = storage
        helper.standardInput = FileHandle.nullDevice; helper.standardOutput = FileHandle.nullDevice; helper.standardError = FileHandle.nullDevice
        do { try helper.run() } catch { try? FileManager.default.removeItem(at: mark); throw error }
        return helper
    }

    public func pending() -> (resume: Resume, failed: Bool)? {
        guard let data = try? Data(contentsOf: mark), let resume = try? JSONDecoder().decode(Resume.self, from: data) else { return nil }
        return (resume, FileManager.default.fileExists(atPath: failure.path))
    }
    /// Tells the helper that this version runs.
    public func confirm() {
        try? FileManager.default.removeItem(at: mark)
        try? FileManager.default.removeItem(at: failure)
    }
}
