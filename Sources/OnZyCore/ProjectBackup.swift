import Foundation
import CryptoKit

/// Store ordinary source files outside the writable workspace. Never follow links on restore.
public struct ProjectBackup: Sendable {
    private let project: URL, directory: URL
    private var before: URL { directory.appendingPathComponent("before") }
    private var manifest: URL { directory.appendingPathComponent("after.json") }
    private var fm: FileManager { .default }
    public init(project: URL, id: UUID, storage: URL = Storage.root) throws {
        self.project = project.resolvingSymlinksInPath().standardizedFileURL
        directory = storage.resolvingSymlinksInPath().appendingPathComponent("Versions/\(id)")
        guard !AgentPaths.protected(project), self.project.path == project.standardizedFileURL.path, self.project.path != "/",
              !directory.path.lowercased().hasPrefix(self.project.path.lowercased() + "/"),
              !self.project.path.lowercased().hasPrefix(storage.path.lowercased() + "/") else {
            throw ProviderError("Vyberte samostatnou složku projektu mimo data OnZy.")
        }
    }

    private func scan(_ base: URL, copying: Bool = false) throws -> [String:String] {
        var result = [String:String]()
        var size: Int64 = 0
        func visit(_ relative: String) throws {
            let folder = base.appendingPathComponent(relative)
            guard try fm.attributesOfItem(atPath: folder.path)[.type] as? FileAttributeType == .typeDirectory else {
                throw ProviderError("Neplatná složka projektu.")
            }
            for name in try fm.contentsOfDirectory(atPath: folder.path) {
                if AgentPaths.sensitive(name) { continue }
                let key = relative.isEmpty ? name : relative + "/" + name
                let url = base.appendingPathComponent(key)
                let attrs = try fm.attributesOfItem(atPath: url.path)
                switch attrs[.type] as? FileAttributeType {
                case .typeDirectory:
                    if ![".git",".build","node_modules","DerivedData"].contains(name), !name.hasSuffix(".app"),
                       // What Cargo builds: large, changes every time and can be made again.
                       !(name == "target" && fm.fileExists(atPath: folder.appendingPathComponent("Cargo.toml").path)) { try visit(key) }
                case .typeRegular:
                    if name == ".DS_Store" { continue }
                    if copying {
                        size += (attrs[.size] as? NSNumber)?.int64Value ?? 0
                        guard size <= Self.cap else { throw ProviderError("Projekt přesahuje 2 GB. Vyberte menší složku.") }
                    }
                    let data = try Data(contentsOf: url, options: .mappedIfSafe)
                    result[key] = Data(SHA256.hash(data: data)).base64EncodedString() + "-\(attrs[.posixPermissions] ?? 0)"
                    if copying {
                        let target = before.appendingPathComponent(key)
                        try fm.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
                        try fm.copyItem(at: url, to: target)
                    }
                case .typeSymbolicLink: result[key] = "link:" + (try fm.destinationOfSymbolicLink(atPath: url.path))
                default: break
                }
            }
        }
        try visit("")
        return result
    }

    public static let cap: Int64 = 2_000_000_000
    public static func prune(storage: URL = Storage.root, now: Date = Date(), cap: Int64 = 2_000_000_000) throws {
        let fm = FileManager.default
        let root = storage.appendingPathComponent("Versions")
        guard fm.fileExists(atPath:root.path) else { return }
        guard try fm.attributesOfItem(atPath:root.path)[.type] as? FileAttributeType == .typeDirectory else { throw ProviderError("Neplatná cesta pro snímky.") }
        var entries: [(URL,Date)] = []
        for url in try fm.contentsOfDirectory(at:root,includingPropertiesForKeys:nil) where UUID(uuidString:url.lastPathComponent) != nil {
            let attrs = try fm.attributesOfItem(atPath:url.path)
            if attrs[.type] as? FileAttributeType == .typeDirectory, let date = attrs[.modificationDate] as? Date { entries.append((url,date)) }
        }
        var bytes: Int64 = 0
        for (url,date) in entries.sorted(by: { $0.1 > $1.1 }) {
            var total: Int64 = 0
            if let files = fm.enumerator(at:url,includingPropertiesForKeys:[.fileSizeKey,.isRegularFileKey]) {
                for case let file as URL in files {
                    let info = try file.resourceValues(forKeys:[.fileSizeKey,.isRegularFileKey])
                    if info.isRegularFile == true { total += Int64(info.fileSize ?? 0) }
                }
            }
            if now.timeIntervalSince(date) > 30 * 86400 || bytes + total > cap {
                try fm.removeItem(at:url)
            } else { bytes += total }
        }
    }

    public func capture() throws {
        let storage = directory.deletingLastPathComponent().deletingLastPathComponent()
        try Self.prune(storage:storage)
        try fm.createDirectory(at: directory.deletingLastPathComponent(), withIntermediateDirectories: true)
        try fm.createDirectory(at: directory, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        var complete = false
        defer { if !complete { try? fm.removeItem(at: directory) } }
        try fm.createDirectory(at: before, withIntermediateDirectories: false)
        let start = try scan(project, copying: true)
        try JSONEncoder().encode(start).write(to: directory.appendingPathComponent("start.json"), options: .atomic)
        try Data(project.path.utf8).write(to: directory.appendingPathComponent("path"))
        try Self.prune(storage:storage)
        guard fm.fileExists(atPath:before.path) else { throw ProviderError("Snímek přesahuje 2 GB.") }
        complete = true
    }

    private func original() throws -> [String:String] {
        guard try Data(contentsOf: directory.appendingPathComponent("path")) == Data(project.path.utf8) else { throw ProviderError("Záloha patří jinému projektu.") }
        return try JSONDecoder().decode([String:String].self, from: Data(contentsOf: directory.appendingPathComponent("start.json")))
    }
    private func changed(_ a: [String:String], _ b: [String:String]) -> [String] {
        Set(a.keys).union(b.keys).filter { a[$0] != b[$0] }.sorted()
    }
    public func finish() throws -> [String] {
        let start = try original(), end = try scan(project)
        try JSONEncoder().encode(end).write(to: manifest, options: .atomic)
        try Self.prune(storage:directory.deletingLastPathComponent().deletingLastPathComponent())
        guard fm.fileExists(atPath:manifest.path) else { throw ProviderError("Snímek přesáhl limit. Obnova není dostupná.") }
        return changed(start,end).map { (start[$0] == nil ? "+ " : end[$0] == nil ? "− " : "• ") + $0 }
    }
    var captured: Bool { fm.fileExists(atPath: before.path) }
    var finished: Bool { captured && fm.fileExists(atPath: manifest.path) }
    func discard() { try? fm.removeItem(at: directory) }
    /// What to put back. Throws when somebody changed the same files since.
    func check() throws -> (keys: [String], start: [String:String]) {
        let start = try original(), end = try JSONDecoder().decode([String:String].self, from: Data(contentsOf: manifest))
        let current = try scan(project), keys = changed(start,end)
        guard keys.allSatisfy({ !$0.hasPrefix("/") && !$0.split(separator:"/").contains("..") && !AgentPaths.sensitive($0) }) else { throw ProviderError("Nepovolená cesta ve snímku.") }
        let stored = try scan(before)
        for key in keys {
            guard current[key] == end[key], stored[key] == start[key], end[key]?.hasPrefix("link:") != true else {
                throw ProviderError("Obnova zastavena. Pozdější změna nebo symbolický odkaz u \(key).")
            }
            var parent = project
            for part in key.split(separator:"/").dropLast() {
                parent.appendPathComponent(String(part))
                if let attrs = try? fm.attributesOfItem(atPath: parent.path), attrs[.type] as? FileAttributeType != .typeDirectory {
                    throw ProviderError("Změněná cesta \(key).")
                }
            }
            if end[key] == nil, fm.fileExists(atPath: project.appendingPathComponent(key).path) { throw ProviderError("Cesta je obsazena. \(key)") }
        }
        return (keys, start)
    }
    public func restore() throws {
        let (keys, start) = try check()
        for key in keys {
            let target = project.appendingPathComponent(key)
            if start[key] == nil { try fm.removeItem(at: target) }
            else {
                let source = before.appendingPathComponent(key)
                try fm.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
                try Data(contentsOf: source).write(to: target, options: .atomic)
                let mode = try fm.attributesOfItem(atPath: source.path)[.posixPermissions]!
                try fm.setAttributes([.posixPermissions: mode], ofItemAtPath: target.path)
            }
        }
    }
}
