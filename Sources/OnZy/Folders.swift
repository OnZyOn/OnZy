import AppKit
import OnZyCore
import SwiftUI

extension AppModel {
    /// The folder of the open task, or the one a new task will go to.
    var currentFolder: TaskFolder? { selection == nil ? folders.first { $0.id == newFolder } : folders.of(selection) }

    func newTask(in folder: UUID) {
        selection = nil; newFolder = folder
        if let i = folders.firstIndex(where: { $0.id == folder }), folders[i].collapsed { folders[i].collapsed = false }
        focusRequest += 1
    }
    func move(_ thread: UUID, to folder: UUID?) {
        guard runs.contains(where: { $0.threadID == thread }) else { return }
        folders.move(thread, to: folder)
        if let i = folders.firstIndex(where: { $0.id == folder }) { folders[i].collapsed = false }
    }
    /// Asks for a name. A task can go straight into the new folder.
    func askNewFolder(for thread: UUID? = nil) { folderName = ""; naming = .new(thread) }
    func askRename(_ folder: TaskFolder) { folderName = folder.name; naming = .rename(folder.id) }
    func finishNaming() {
        let name = String(folderName.trimmingCharacters(in: .whitespacesAndNewlines).prefix(60)), request = naming
        naming = nil
        guard !name.isEmpty, let request else { return }
        switch request {
        case .new(let thread):
            let folder = TaskFolder(name: name)
            folders.insert(folder, at: 0)
            if let thread { move(thread, to: folder.id) } else { newTask(in: folder.id) }
        case .rename(let id):
            if let i = folders.firstIndex(where: { $0.id == id }) { folders[i].name = name }
        }
    }
    /// Only the grouping goes away; the tasks and their files stay.
    func removeFolder(_ id: UUID) {
        folders.removeAll { $0.id == id }
        if newFolder == id { newFolder = nil }
    }

    func related(to thread: UUID?, in folder: UUID?, web: Bool) -> RelatedTasks {
        RelatedTasks(of: thread, in: folder, folders: folders, runs: runs, everywhere: settings.sharesFolders, web: web)
    }
    /// Where a task without a chosen project works. One that has already started stays with its files, even after it is moved.
    func automaticWorkspace(_ prior: [Run], _ folder: TaskFolder?) -> URL {
        prior.last { $0.automaticWorkspace == true }?.folder ?? folder?.workspaceURL()
            ?? Storage.root.deletingLastPathComponent().appendingPathComponent("OnZy 0.3 Workspace", isDirectory: true)
    }

    /// Dragged text from elsewhere must not look like a task.
    static func dragText(_ thread: UUID) -> String { "onzy-ukol:" + thread.uuidString }
    @discardableResult func drop(_ texts: [String], to folder: UUID?) -> Bool {
        let ids = texts.compactMap { $0.hasPrefix("onzy-ukol:") ? UUID(uuidString: String($0.dropFirst(10))) : nil }
        ids.forEach { move($0, to: folder) }
        return !ids.isEmpty
    }
}

struct FolderRow: View {
    @ObservedObject var model: AppModel
    let folder: TaskFolder, count: Int, open: Bool
    var body: some View {
        HStack(spacing: 6) {
            Button {
                if let i = model.folders.firstIndex(where: { $0.id == folder.id }) { model.folders[i].collapsed.toggle() }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: open ? "chevron.down" : "chevron.right").font(.caption2.bold()).frame(width: 10).foregroundStyle(.secondary)
                    Image(systemName: "folder.fill").foregroundStyle(Color.accentColor)
                    Text(folder.name).fontWeight(.medium).lineLimit(1)
                    Spacer(minLength: 0)
                    Text(String(count)).font(.caption).foregroundStyle(.secondary).monospacedDigit()
                }.contentShape(Rectangle())
            }
            .buttonStyle(.plain).accessibilityLabel("Složka \(folder.name), úkolů: \(count)").accessibilityValue(open ? "rozbalená" : "sbalená")
            Button { model.newTask(in: folder.id) } label: { Image(systemName: "plus").frame(width: 20, height: 20).contentShape(Rectangle()) }
                .buttonStyle(.plain).help("Nový úkol ve složce \(folder.name)").accessibilityLabel("Nový úkol ve složce \(folder.name)")
        }
        .padding(.vertical, 3).help(folder.name)
        .contextMenu {
            Button("Nový úkol ve složce") { model.newTask(in: folder.id) }
            Button("Přejmenovat…") { model.askRename(folder) }
            Divider()
            Button("Zrušit složku, úkoly ponechat") { model.removeFolder(folder.id) }
        }
    }
}

/// Anything in the sidebar a task can be dropped on; nil is "outside folders".
struct TaskDrop: ViewModifier {
    @ObservedObject var model: AppModel
    let folder: UUID?
    func body(content: Content) -> some View {
        content.dropDestination(for: String.self) { texts, _ in model.dropTarget = nil; return model.drop(texts, to: folder) } isTargeted: { over in
            if over { model.dropTarget = .some(folder) } else if model.dropTarget == .some(folder) { model.dropTarget = nil }
        }
    }
}
