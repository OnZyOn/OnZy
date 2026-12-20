import Foundation

/// Ways of working the user can switch on for a conversation.
/// Grilling and Domain Modeling are Czech adaptations of Matt Pocock's skills (MIT, see LICENCE-TRETICH-STRAN.md).
public enum Skill: String, Codable, CaseIterable, Sendable, Identifiable {
    case grilling, domainModeling, graphify, playwright
    public var id: String { rawValue }
    public var name: String {
        switch self {
        case .grilling: "Grilling"
        case .domainModeling: "Domain Modeling"
        case .graphify: "Graphify"
        case .playwright: "Playwright"
        }
    }
    /// A conversation in rounds with one strong model, instead of a plan and a final check.
    public var isInterview: Bool { self == .grilling || self == .domainModeling }
    var system: String { self == .domainModeling ? Self.domainText : Self.grillingText }

    static let finishedMarker = "<<<HOTOVO>>>"
    private static let rounds = """
    Ptej se v kolech. Do jednoho kola dej všechna rozhodnutí, která jde učinit už teď, tedy ta, jejichž předpoklady jsou vyřešené. Otázka, která závisí na jiné otevřené otázce, patří až do dalšího kola. Po kole skonči a počkej na odpovědi.
    Fakta zjišťuješ ty, nikdy uživatel: když máš složku, podívej se do ní. Rozhodnutí dělá uživatel; předlož mu je a počkej. Co nemůžeš ověřit, řekni otevřeně. Úkol sám neřeš a nic neprováděj.
    Tvar odpovědi (jazykem uživatele, stručně, uživateli vykej):
    **Zatím rozhodnuto:** odrážky se vším, co už v konverzaci platí (v prvním kole vynech)
    ### 1. Název otázky
    Otázka, případně s možnostmi.
    **Doporučuji:** tvoje odpověď a jednou větou proč
    Otázky čísluj a formuluj tak, aby „ano“ znamenalo souhlas s doporučením.
    Když už nezbývá žádná otevřená větev, nepokládej další otázky. Shrň společné porozumění do odrážek, požádej o jeho potvrzení a na úplný konec napiš samostatný řádek \(finishedMarker)
    """
    static let grillingText = """
    Vedeš neúprosný rozhovor o záměru, plánu nebo rozhodnutí uživatele, dokud si úplně nerozumíte. Představ si strom rozhodnutí: z každého vyrůstají další. Projdi všechny větve a nic nenech tiše předpokládané. Hledej slabá místa, rozpory a okrajové případy, ne souhlas.
    \(rounds)
    """
    static let domainText = """
    Aktivně buduješ a zpřesňuješ doménový model projektu: společný slovník a zásadní rozhodnutí.
    - Když uživatel použije výraz v rozporu se slovníkem, hned na to upozorni a zeptej se, co platí.
    - Za neurčitá nebo přetížená slova navrhni jeden přesný výraz.
    - Vztahy mezi pojmy zkoušej na konkrétních situacích, hlavně okrajových.
    - Když máš složku, porovnej tvrzení uživatele s kódem a na rozpor upozorni.
    \(rounds)

    Jakmile je pojem vyjasněný, hned ho zapiš. Soubory nezapisuješ sám: vrať jejich úplné nové znění na konci odpovědi a uživatel je uloží. Každý takto:
    <<<SOUBOR GLOSSARY.md>>>
    celý obsah
    <<<KONEC>>>
    Vracej jen soubory, které se změnily, vždy celé a bez ztráty dosavadního obsahu. Povolené jsou GLOSSARY.md, GLOSSARY-MAP.md (jen když má projekt víc kontextů) a docs/adr/0001-kratky-nazev.md, i uvnitř podsložek jednotlivých kontextů.

    GLOSSARY.md je jen slovník, bez podrobností o implementaci. Tvar: nadpis # Název kontextu, jedna až dvě věty o něm, ## Language a pojmy:
    **Objednávka**:
    Co to je, nejvýš dvě věty. Jiné pojmy slovníku uvnitř definice piš **tučně**.
    _Avoid_: synonyma, kterým se vyhnout
    Vyber vždy jeden výraz. Patří sem jen pojmy vlastní tomuto projektu, ne obecné programátorské.

    ADR navrhni jen tehdy, když je rozhodnutí zároveň těžko vratné, bez vysvětlení překvapivé a vzešlo ze skutečného výběru mezi možnostmi. Stačí nadpis a jedna až tři věty: souvislosti, rozhodnutí, důvod. Čísluj za nejvyšším existujícím.
    """

    static func parse(_ reply: String) -> (text: String, files: [(path: String, text: String)], finished: Bool) {
        var files: [(String, String)] = []
        let block = #/(?s)<<<SOUBOR ([^>\n]+)>>>\n(.*?)\n?<<<KONEC>>>/#
        for match in reply.matches(of: block) {
            var body = String(match.2).trimmingCharacters(in: .whitespacesAndNewlines)
            if body.hasPrefix("```"), body.hasSuffix("```"), let line = body.firstIndex(of: "\n") { body = body[line...].dropLast(3).trimmingCharacters(in: .whitespacesAndNewlines) }
            let path = match.1.trimmingCharacters(in: .whitespaces)
            if Draft.allows(path), !body.isEmpty { files.append((path, body + "\n")) }
        }
        let text = reply.replacing(block, with: "").replacingOccurrences(of: finishedMarker, with: "").trimmingCharacters(in: .whitespacesAndNewlines)
        return (text, files, reply.contains(finishedMarker))
    }
}

/// A file Domain Modeling wants to write. Only the user saves it.
public struct Draft: Codable, Sendable, Equatable, Identifiable {
    public var path: String, text: String
    /// What the file said when the draft was made; nil when there was none.
    public var base: String?
    public var saved: Bool?
    public var id: String { path }

    static func allows(_ path: String) -> Bool {
        path.wholeMatch(of: #/(?:[\p{L}\p{N}_-][\p{L}\p{N}._ -]*/)*(?:GLOSSARY\.md|GLOSSARY-MAP\.md|docs/adr/\d{4}-[a-z0-9-]+\.md)/#) != nil && !path.contains("..")
    }
    static func current(_ path: String, in folder: URL?) -> String? {
        folder.flatMap { folder in
            guard let url = try? AgentPaths.resolve(path,root:folder,access:.read) else { return nil }
            return try? String(contentsOf:url,encoding:.utf8)
        }
    }
    /// Drafts of earlier rounds nobody saved yet. A file the user has changed meanwhile wins over its draft.
    static func pending(_ drafts: [Draft], in folder: URL?) -> [Draft] {
        drafts.filter { $0.saved != true && current($0.path, in: folder) == $0.base }
    }
    public func write(to folder: URL) throws {
        let target = folder.appendingPathComponent(path), files = FileManager.default
        var parent = target.deletingLastPathComponent()
        while !files.fileExists(atPath: parent.path) { parent.deleteLastPathComponent() }
        let root = folder.resolvingSymlinksInPath().path, real = parent.resolvingSymlinksInPath().path
        let isLink = (try? files.destinationOfSymbolicLink(atPath: target.path)) != nil
        guard !AgentPaths.protected(target), Self.allows(path), !isLink, real == root || real.hasPrefix(root + "/") else { throw ProviderError("Soubor \(path) leží mimo složku, proto ho OnZy nezapsal.") }
        if files.fileExists(atPath: target.path) {
            let now = Self.current(path, in: folder)
            if now == text { return }
            guard now != nil, now == base else {
                throw ProviderError("Soubor \(path) se mezitím změnil, nebo ve složce už byl. OnZy ho nepřepsal. Pokračujte v rozhovoru s připojenou složkou a návrh se připraví znovu.")
            }
        }
        try files.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
        try text.write(to: target, atomically: true, encoding: .utf8)
    }
}
