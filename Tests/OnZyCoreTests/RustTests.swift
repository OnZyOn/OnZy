import Foundation
import Testing
@testable import OnZyCore

@Test func rustIsRecognised() throws {
    for text in ["Napiš to v Rustu", "RUST", "projekt s rustem", "rustový server", "spusť cargo test", "oprav src/main.rs"] { #expect(Rust.concerns(text), "\(text)") }
    for text in ["I trust you", "frustrace", "rustikální kuchyně", "Napiš e-mail", "https://example.rs.cz/x"] { #expect(!Rust.concerns(text), "\(text)") }
    let fm = FileManager.default, folder = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let inner = folder.appendingPathComponent("src-tauri")
    try fm.createDirectory(at: inner, withIntermediateDirectories: true)
    defer { try? fm.removeItem(at: folder) }
    let run = Run(task: "Oprav chybu", folder: folder)
    #expect(!Rust.applies(to: run))
    try Data().write(to: inner.appendingPathComponent("Cargo.toml"))
    #expect(Rust.applies(to: run))
}

@Test func rustNotesSayWhetherCodeCanBeCompiled() {
    #expect(Rust.agentNote(cargo: true).contains("cargo clippy"))
    #expect(Rust.agentNote(cargo: false).contains(Rust.installCommand))
    #expect(!Rust.hasCargo(["/nikde"]))
    #expect(AgentTools.environment(.workspace)["CARGO_HOME"]?.hasPrefix("/private/") == true)
    #expect(AgentTools.environment(.full)["CARGO_HOME"] == nil)
}

@Test func cargoBuildsStayOutOfSnapshots() throws {
    let fm = FileManager.default, base = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
    let root = base.appendingPathComponent("project")
    for path in ["app/target", "jine/target"] { try fm.createDirectory(at: root.appendingPathComponent(path), withIntermediateDirectories: true) }
    defer { try? fm.removeItem(at: base) }
    try Data("a".utf8).write(to: root.appendingPathComponent("app/Cargo.toml"))
    let backup = try ProjectBackup(project: root, id: UUID(), storage: base.appendingPathComponent("store"))
    try backup.capture()
    for path in ["app/target/x.o", "app/main.rs", "jine/target/cil.txt"] { try Data("b".utf8).write(to: root.appendingPathComponent(path)) }
    #expect(try backup.finish() == ["+ app/main.rs", "+ jine/target/cil.txt"])
}
