import OnZyCore
import SwiftUI

struct PromptTemplate: Identifiable {
    let title: String, hint: String, icon: String, text: String
    var id: String { title }

    static let groups: [(name: String, items: [PromptTemplate])] = [
        ("Psaní", [
            .init(title: "Napsat e-mail", hint: "Zdvořilý a k věci", icon: "envelope",
                  text: "Napiš e-mail pro [komu] o tom, že [co potřebuji sdělit]. Tón zdvořilý a věcný, nejvýš 120 slov."),
            .init(title: "Zjednodušit text", hint: "Srozumitelně a kratší", icon: "text.alignleft",
                  text: "Přepiš tento text srozumitelněji a kratší, význam zachovej:\n\n[text]"),
            .init(title: "Shrnout", hint: "Hlavní body a další kroky", icon: "list.bullet",
                  text: "Shrň tento text do pěti bodů a na konec napiš, co z něj pro mě plyne:\n\n[text]"),
        ]),
        ("Kód", [
            .init(title: "Napsat skript", hint: "S ukázkou použití", icon: "terminal",
                  text: "Napiš skript v jazyce Python, který [co má dělat]. Přidej ošetření chyb a ukázku použití."),
            .init(title: "Nový projekt v Rustu", hint: "Nejdřív přidejte prázdnou složku", icon: "gearshape.2",
                  text: "Založ v připojené složce projekt v Rustu: [co má program dělat]. Napiš testy, spusť cargo fmt, clippy a test a popiš, jak program spustit."),
            .init(title: "Zkontrolovat složku s kódem", hint: "Nejdřív přidejte složku", icon: "magnifyingglass",
                  text: "Projdi kód v připojené složce. Najdi chyby a bezpečnostní rizika, seřaď je podle závažnosti a ke každému navrhni opravu."),
            .init(title: "Najít chybu", hint: "Příčina a oprava", icon: "ladybug",
                  text: "Najdi příčinu této chyby, vysvětli ji a navrhni opravu:\n\n[chybová hláška a kód]"),
        ]),
        ("Rozhodování", [
            .init(title: "Porovnat možnosti", hint: "Tabulka a doporučení", icon: "scalemass",
                  text: "Porovnej [možnost A] a [možnost B] pro [můj účel]. Udělej tabulku výhod, nevýhod a ceny a jednu možnost mi doporuč."),
            .init(title: "Naplánovat projekt", hint: "Kroky, čas, rizika", icon: "calendar",
                  text: "Připrav plán projektu: [cíl]. Rozděl ho na kroky s odhadem času, uveď rizika a čím začít."),
        ]),
    ]
}

struct PromptPanel: View {
    @ObservedObject var model: AppModel
    var body: some View {
        VStack(spacing: 0) {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                section("Dovednosti") {
                    ForEach(Skill.allCases) { skill in
                        PromptRow(title: skill.name, hint: skill.hint, icon: model.skill == skill ? "checkmark" : skill.icon) { model.toggle(skill) }
                            .background(model.skill == skill ? Theme.raised : .clear, in: RoundedRectangle(cornerRadius: 8))
                            .accessibilityAddTraits(model.skill == skill ? .isSelected : [])
                    }
                }
                if !model.prompts.isEmpty {
                    section("Moje") {
                        ForEach(model.prompts) { prompt in
                            PromptRow(title: prompt.text, hint: nil, icon: "bookmark") { model.insert(prompt.text) }
                                .contextMenu { Button("Odebrat", role: .destructive) { model.prompts.removeAll { $0.id == prompt.id } } }
                        }
                    }
                }
                ForEach(PromptTemplate.groups, id: \.name) { group in
                    section(group.name) {
                        ForEach(group.items) { item in PromptRow(title: item.title, hint: item.hint, icon: item.icon) { model.insert(item.text) } }
                    }
                }
            }
            .padding(14).frame(maxWidth: .infinity, alignment: .leading)
        }
            Button { model.saveDraftAsPrompt() } label: { Label("Uložit zadání jako prompt", systemImage: "bookmark").frame(maxWidth: .infinity) }
                .disabled(model.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .padding(14).overlay(alignment: .top) { Rectangle().fill(Theme.line).frame(height: 1) }
            RingPanel(model: model, voice: model.voice)
        }
        .background(Theme.side)
    }
    private func section(_ name: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(name).font(.callout.weight(.semibold)).foregroundStyle(.secondary).padding(.leading, 8).padding(.bottom, 4)
            content()
        }
    }
}

struct PromptRow: View {
    let title: String, hint: String?, icon: String
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: icon).foregroundStyle(.secondary).frame(width: 18)
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).lineLimit(2)
                    if let hint { Text(hint).font(.caption).foregroundStyle(.secondary) }
                }
                Spacer(minLength: 0)
            }
        }
        .buttonStyle(RowButton())
    }
}

/// The row lights up while pressed; no state needed.
struct RowButton: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.padding(8).contentShape(Rectangle())
            .background(configuration.isPressed ? Theme.raised : .clear, in: RoundedRectangle(cornerRadius: 8))
    }
}
