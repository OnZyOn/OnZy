import Foundation

/// Runs a command line tool, streams its stdout line by line and supports cancellation.
public final class ProcessRunner: @unchecked Sendable {
    public struct Output: Sendable { public var status: Int32; public var lines: [String]; public var stderr: String }
    public enum Failure: LocalizedError {
        case timeout
        public var errorDescription: String? { "Model neodpověděl v časovém limitu." }
    }

    private let process = Process()
    private let stdin = Pipe(), stdout = Pipe(), stderr = Pipe()
    private let lock = NSLock()
    private var lines: [String] = []
    private var errorData = Data()
    private var stopped = false, timedOut = false
    private let writeQueue = DispatchQueue(label: "onzy.stdin")
    public var onLine: (@Sendable (String, ProcessRunner) -> Void)?

    public init(_ executable: URL, _ arguments: [String], cwd: URL? = nil, environment extra: [String: String] = [:]) {
        process.executableURL = executable
        process.arguments = arguments
        process.currentDirectoryURL = cwd
        process.environment = Tools.environment(for: executable).merging(extra) { $1 }
        process.standardInput = stdin; process.standardOutput = stdout; process.standardError = stderr
        _ = fcntl(stdin.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    }

    public func write(_ text: String) {
        writeQueue.async { try? self.stdin.fileHandleForWriting.write(contentsOf: Data(text.utf8)) }
    }
    /// One JSON message per line, as the app-server protocol expects.
    func send(_ message: JSON) {
        guard let data = try? JSONSerialization.data(withJSONObject: message) else { return }
        write(String(decoding: data, as: UTF8.self) + "\n")
    }
    public func closeInput() { writeQueue.async { try? self.stdin.fileHandleForWriting.close() } }

    public func stop() {
        lock.lock(); stopped = true; let running = process.isRunning; lock.unlock()
        guard running else { return }
        let pid = process.processIdentifier
        if pid > 1 && getpgid(pid) == pid { kill(-pid,SIGTERM) }
        else { process.terminate() }
        DispatchQueue.global().asyncAfter(deadline: .now() + 3) {
            if self.process.isRunning { kill(self.process.processIdentifier, SIGKILL) }
        }
    }

    /// Pass `input: nil` to keep stdin open for a conversation driven from `onLine`.
    public func run(input: String?, timeout: TimeInterval) async throws -> Output {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (c: CheckedContinuation<Output, Error>) in
                DispatchQueue.global().async { c.resume(with: Result { try self.runBlocking(input, timeout) }) }
            }
        } onCancel: { stop() }
    }

    private func runBlocking(_ input: String?, _ timeout: TimeInterval) throws -> Output {
        let exited = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in exited.signal() }
        lock.lock()
        if stopped { lock.unlock(); throw CancellationError() }
        do { try process.run() } catch { lock.unlock(); throw error }
        lock.unlock()

        let readers = DispatchGroup()
        Thread.detachNewThread(entering: readers) { self.readLines() }
        Thread.detachNewThread(entering: readers) {
            while case let d = self.stderr.fileHandleForReading.availableData, !d.isEmpty {
                self.lock.lock(); self.errorData.append(d); self.lock.unlock()
            }
        }
        if let input { write(input); closeInput() }

        if exited.wait(timeout: .now() + timeout) == .timedOut {
            timedOut = true; stop(); exited.wait()
        }
        // A grandchild may keep the pipe open; do not wait for it forever.
        _ = readers.wait(timeout: .now() + 2)
        closeInput()
        if timedOut { throw Failure.timeout }
        lock.lock(); defer { lock.unlock() }
        return Output(status: process.terminationStatus, lines: lines, stderr: String(decoding: errorData, as: UTF8.self))
    }

    private func readLines() {
        var buffer = Data()
        func emit(_ data: Data) {
            let line = String(decoding: data, as: UTF8.self)
            lock.lock(); lines.append(line); lock.unlock()
            onLine?(line, self)
        }
        while case let d = stdout.fileHandleForReading.availableData, !d.isEmpty {
            buffer.append(d)
            while let i = buffer.firstIndex(of: 10) {
                emit(Data(buffer[buffer.startIndex..<i]))
                buffer = Data(buffer[(i + 1)...])
            }
        }
        if !buffer.isEmpty { emit(buffer) }
    }
}

private extension Thread {
    static func detachNewThread(entering group: DispatchGroup, _ work: @escaping () -> Void) {
        group.enter()
        detachNewThread { work(); group.leave() }
    }
}

public enum Tools {
    static var searchPaths: [String] {
        let home = NSHomeDirectory()
        return ["\(home)/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", "\(home)/.npm-global/bin", "\(home)/.codex/bin", "\(home)/.cargo/bin", "/opt/homebrew/opt/rustup/bin"]
    }
    public static func find(_ name: String) -> URL? {
        (searchPaths.map { "\($0)/\(name)" } + ["/Applications/Codex.app/Contents/Resources/\(name)"])
            .first { FileManager.default.isExecutableFile(atPath: $0) }
            .map { URL(fileURLWithPath: $0) }
    }
    /// API keys are removed on purpose: the app must only ever use the subscription login.
    static func environment(for executable: URL, base: [String: String] = ProcessInfo.processInfo.environment) -> [String: String] {
        let keep: Set = ["CODEX_HOME", "CLAUDE_CONFIG_DIR"]
        var env = base.filter { key, _ in
            keep.contains(key) || !["ANTHROPIC_", "CLAUDE", "OPENAI_", "CODEX_", "GEMINI_", "GOOGLE_", "ANTIGRAVITY_", "COPILOT_", "GITHUB_", "GH_"].contains { key.hasPrefix($0) }
        }
        env["PATH"] = ([executable.deletingLastPathComponent().path] + searchPaths + ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]).joined(separator: ":")
        return env
    }
    /// Empty folder used when the task has no folder of its own.
    static var emptyFolder: URL {
        let url = Storage.root.appendingPathComponent("prazdna-slozka")
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }
}

typealias JSON = [String: Any]
func parseJSON(_ text: String) -> JSON? {
    (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? JSON
}
extension Dictionary where Key == String, Value == Any {
    func obj(_ k: String) -> JSON? { self[k] as? JSON }
    func str(_ k: String) -> String? { self[k] as? String }
    func num(_ k: String) -> Double? { (self[k] as? NSNumber)?.doubleValue }
    func int(_ k: String) -> Int { (self[k] as? NSNumber)?.intValue ?? 0 }
}
