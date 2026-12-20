import Foundation

/// What every model is told when the work is about Rust. It switches itself on; there is nothing to set.
public enum Rust {
    public static let installCommand = "brew install rustup && $(brew --prefix rustup)/bin/rustup toolchain install stable --profile minimal -c clippy -c rustfmt"

    public static func concerns(_ text: String) -> Bool {
        text.firstMatch(of: #/(?i)\b(?:rust(?:u|em|ov\p{L}*|c|up|fmt|lang)?|cargo|clippy|[\w-]+\.rs)\b/#) != nil
    }
    /// A Rust project: Cargo.toml in the folder itself or one level below (src-tauri, crates of a mixed project).
    static func isProject(_ folder: URL) -> Bool {
        let fm = FileManager.default
        func manifest(_ url: URL) -> Bool { fm.fileExists(atPath: url.appendingPathComponent("Cargo.toml").path) }
        if manifest(folder) { return true }
        return ((try? fm.contentsOfDirectory(atPath: folder.path)) ?? []).contains { !$0.hasPrefix(".") && manifest(folder.appendingPathComponent($0)) }
    }
    static func applies(to run: Run) -> Bool {
        concerns(run.task) || run.context.map(concerns) == true || run.folders.contains(where: isProject)
    }
    static func hasCargo(_ paths: [String] = Tools.searchPaths) -> Bool {
        paths.contains { FileManager.default.isExecutableFile(atPath: $0 + "/cargo") }
    }

    static let rules = """
    Pravidla pro Rust (platí, jen když se úkol Rustu týká):
    - Drž se edice a minimální verze (edition, rust-version) z Cargo.toml a zvyklostí projektu. Nový projekt dělej v edici 2024.
    - Předávej výpůjčky (&str, &[T]), clone() jen s důvodem, ne jako útěk před borrow checkerem. Stavy vyjadřuj pomocí enum a match, ne příznaky a texty.
    - Chyby vracej jako Result s operátorem ?. Mimo testy a prokazatelně nemožné případy nepoužívej unwrap(), expect() ani panic!. V knihovně měj vlastní typ chyby.
    - unsafe jen když to jinak nejde, s komentářem // SAFETY: proč je to v pořádku.
    - V async kódu neblokuj vlákno a nedrž zámek přes .await. Mezi vlákny sdílej přes Arc a Mutex nebo kanály.
    - Nejdřív standardní knihovna. Závislost přidej, jen když opravdu pomůže; názvy crates, verze ani jejich funkce si nevymýšlej.
    """
    /// For the agent, which can also run things.
    static func agentNote(cargo: Bool) -> String {
        rules + "\n" + (cargo ? """
        Postup: nový projekt založ přes cargo init, závislosti přidávej přes cargo add. Průběžně spouštěj cargo check, na konci cargo fmt, cargo clippy --all-targets -- -D warnings a cargo test. Varování oprav, neumlčuj je přes #[allow]. Ke každé nové logice napiš test.
        Při chybě čti celé hlášení kompilátoru, podrobnosti dá rustc --explain KÓD. Cargo.lock nemaž a složku target neupravuj.
        Balíčky se stahují do dočasné složky OnZy (CARGO_HOME), proto první sestavení trvá déle. Programy neinstaluj přes cargo install.
        """ : """
        Na tomto Macu není cargo, takže kód nejde přeložit ani otestovat. Napiš ho i s testy, nic neinstaluj a v odpovědi jasně uveď, že nebyl přeložen. Přidej příkaz, kterým uživatel Rust nainstaluje: \(installCommand)
        """)
    }
}
