import Foundation

extension Storage {
    public static var previous: URL { root.deletingLastPathComponent().appendingPathComponent("OnZy") }

    /// Copy only history and user preferences. Never import credentials, audit or permissions.
    public static func migrate(from old: URL, to new: URL) throws {
        let fm = FileManager.default
        let marker = new.appendingPathComponent(".imported-v02")
        guard !fm.fileExists(atPath:marker.path) else { return }
        try fm.createDirectory(at:new,withIntermediateDirectories:true)
        let folders = ["photos","snimky","grafy"]
        func copy(_ source: URL, _ destination: URL) throws {
            guard fm.fileExists(atPath:source.path) else { return }
            let type = try fm.attributesOfItem(atPath:source.path)[.type] as? FileAttributeType
            if type == .typeDirectory {
                try fm.createDirectory(at:destination,withIntermediateDirectories:true)
                for name in try fm.contentsOfDirectory(atPath:source.path) {
                    try copy(source.appendingPathComponent(name),destination.appendingPathComponent(name))
                }
            } else if type == .typeRegular && !fm.fileExists(atPath:destination.path) {
                try fm.copyItem(at:source,to:destination)
            }
        }
        for item in folders + ["settings.json","prompts.json","usage.jsonl"] {
            try copy(old.appendingPathComponent(item),new.appendingPathComponent(item))
        }
        let source = old.appendingPathComponent("runs"), target = new.appendingPathComponent("runs")
        try fm.createDirectory(at:target,withIntermediateDirectories:true)
        if fm.fileExists(atPath:source.path) {
            for file in try fm.contentsOfDirectory(at:source,includingPropertiesForKeys:nil) where file.pathExtension == "json" {
                let output = target.appendingPathComponent(file.lastPathComponent)
                guard !fm.fileExists(atPath:output.path),
                      try fm.attributesOfItem(atPath:file.path)[.type] as? FileAttributeType == .typeRegular else { continue }
                let data = try Data(contentsOf:file)
                guard var record = (try? JSONSerialization.jsonObject(with:data)) as? JSON else {
                    try data.write(to:output,options:.atomic)
                    continue
                }
                func remap(_ value: String) -> String? {
                    guard let url = URL(string:value), url.isFileURL,
                          url.pathComponents.starts(with:old.pathComponents) else { return nil }
                    let parts = url.pathComponents.dropFirst(old.pathComponents.count)
                    guard let first = parts.first, folders.contains(first), !parts.contains("..") else { return nil }
                    return new.appendingPathComponent(parts.joined(separator:"/")).absoluteString
                }
                for key in ["photos","earlierPhotos","shots"] {
                    if let urls = record[key] as? [String] { record[key] = urls.compactMap(remap) }
                }
                if let url = record["map"] as? String { record["map"] = remap(url) }
                try JSONSerialization.data(withJSONObject:record).write(to:output,options:.atomic)
            }
        }
        try Data().write(to:marker,options:.atomic)
    }
}
