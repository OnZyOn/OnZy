import Foundation

/// The folders a task may work in. The first one is the main one: commands start there.
public enum FolderList {
    /// A folder inside another brings nothing new, so only the outer one stays.
    public static func adding(_ new: [URL], to current: [URL]) -> [URL] {
        func inside(_ a: URL, _ b: URL) -> Bool { a.pathComponents.starts(with: b.pathComponents) }
        return new.map { $0.resolvingSymlinksInPath().standardizedFileURL }.reduce(into: current) { list, url in
            guard !list.contains(where: { inside(url, $0) }) else { return }
            let place = list.firstIndex { inside($0, url) } ?? list.count
            list.removeAll { inside($0, url) }
            list.insert(url, at: place)
        }
    }
    /// Short names; the whole path where two folders share one.
    public static func labels(_ folders: [URL]) -> [String] {
        folders.map { url in folders.filter { $0.lastPathComponent == url.lastPathComponent }.count > 1 ? url.path : url.lastPathComponent }
    }
}

/// One snapshot for every folder of a task. They are taken back all, or none.
public struct ProjectBackups: Sendable {
    private let parts: [ProjectBackup], labels: [String]
    public init(projects: [URL], id: UUID, storage: URL = Storage.root) throws {
        labels = FolderList.labels(projects)
        parts = try projects.enumerated().map { i, url in try ProjectBackup(project: url, id: Self.id(id, i), storage: storage) }
    }
    /// The first folder keeps the task's own id, so older snapshots stay usable.
    static func id(_ id: UUID, _ index: Int) -> UUID {
        guard index > 0 else { return id }
        var bytes = id.uuid
        bytes.14 ^= UInt8(truncatingIfNeeded: index >> 8)
        bytes.15 ^= UInt8(truncatingIfNeeded: index)
        return UUID(uuid: bytes)
    }
    public func capture() throws {
        var taken: [ProjectBackup] = []
        do {
            for part in parts { try part.capture(); taken.append(part) }
            // Making room for a later folder may have pushed an earlier one out.
            guard parts.allSatisfy(\.captured) else { throw ProviderError("Složky dohromady přesahují 2 GB. Některou odeberte.") }
        } catch {
            taken.forEach { $0.discard() }
            throw error
        }
    }
    public func finish() throws -> [String] {
        var lines: [String] = []
        for (part, label) in zip(parts, labels) {
            lines += try part.finish().map { parts.count == 1 ? $0 : String($0.prefix(2)) + label + "/" + $0.dropFirst(2) }
        }
        guard parts.allSatisfy(\.finished) else { throw ProviderError("Snímek přesáhl limit. Obnova není dostupná.") }
        return lines
    }
    public func restore() throws {
        for part in parts { _ = try part.check() }
        for part in parts { try part.restore() }
    }
}
