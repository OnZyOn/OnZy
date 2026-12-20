import OnZyCore
import SwiftUI

struct UsagePanel: View {
    @ObservedObject var model: AppModel
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                HStack {
                    Text("Limity").font(.headline)
                    Spacer()
                    if model.refreshing { ProgressView().controlSize(.small) } else {
                        Button { model.refresh() } label: { Image(systemName: "arrow.clockwise") }.buttonStyle(.borderless).help("Obnovit limity (⌘R)").accessibilityLabel("Obnovit limity")
                    }
                }
                ForEach(ProviderID.allCases.filter { !model.settings.isOff($0) }) { ProviderLimits(model: model, id: $0, status: model.statuses[$0] ?? .init(state: .checking)) }
                Divider()
                tokens
            }
            .padding(18)
        }
        .background(Theme.side)
    }

    private var tokens: some View {
        let rows = model.tokenTotals
        let top = max(rows.first?.usage.total ?? 1, 1)
        return VStack(alignment: .leading, spacing: 14) {
            Text("Tokeny podle modelu").font(.headline)
            Picker("Období", selection: $model.period) { ForEach(UsagePeriod.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented).labelsHidden()
            if rows.isEmpty { Text("V tomto období zatím nic neběželo.").font(.callout).foregroundStyle(.secondary) }
            ForEach(rows) { row in
                VStack(alignment: .leading, spacing: 4) {
                    HStack { Text(row.model.label); Spacer(); Text(row.usage.total.grouped).monospacedDigit() }
                    Meter(value: Double(row.usage.total) / Double(top), color: row.model.provider.color)
                    Text("vstup \(row.usage.input.grouped) (z mezipaměti \(row.usage.cached.grouped)), výstup \(row.usage.output.grouped)").font(.caption).foregroundStyle(.secondary)
                }
                .accessibilityElement(children: .combine)
            }
            if !rows.isEmpty {
                HStack { Text("Celkem"); Spacer(); Text(rows.reduce(0) { $0 + $1.usage.total }.grouped).monospacedDigit() }.fontWeight(.semibold)
            }
            Text("Jen práce spuštěná v OnZy. Limity nahoře zahrnují celé předplatné.").font(.caption).foregroundStyle(.secondary)
        }
    }
}

struct Meter: View {
    let value: Double, color: Color
    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(.quaternary)
                if value > 0 { Capsule().fill(color).frame(width: max(5, g.size.width * min(value, 1))) }
            }
        }
        .frame(height: 5).accessibilityHidden(true)
    }
}

struct ProviderLimits: View {
    @ObservedObject var model: AppModel
    let id: ProviderID
    let status: ProviderStatus
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(id.name).fontWeight(.semibold).foregroundStyle(id.color)
                Spacer()
                if let plan = status.plan { Text(plan.capitalized).font(.callout).foregroundStyle(.secondary) }
            }
            switch status.state {
            case .checking: Text("Zjišťuji stav…").font(.callout).foregroundStyle(.secondary)
            case .notInstalled:
                Text("Chybí oficiální nástroj \(id.tool). Nainstalujte ho v Terminálu tímto příkazem:").font(.callout).foregroundStyle(.secondary)
                Button("Zkopírovat příkaz") { model.copy(id.installCommand) }
            case .signedOut:
                Text(id.isFree ? id.note : "Přihlaste se účtem, na kterém máte předplatné. Na stránce zvolte pokračování přes Google.").font(.callout).foregroundStyle(.secondary)
                SignInButton(model: model, id: id, title: id.signInTitle)
            case .failed(let why): Text(why).font(.callout).foregroundStyle(.red).lineLimit(5)
            case .ready:
                if status.windows.isEmpty { Text(id.isFree ? id.note : "Limity nejsou k dispozici.").font(.callout).foregroundStyle(.secondary) }
                ForEach(status.windows) { window($0) }
            }
        }
    }
    private func window(_ w: LimitWindow) -> some View {
        let full = w.usedPercent >= model.settings.limitThreshold
        return VStack(alignment: .leading, spacing: 4) {
            HStack { Text(w.title); Spacer(); Text("\(Int(w.usedPercent.rounded())) %").monospacedDigit().foregroundStyle(full ? .red : .primary) }
            Meter(value: w.usedPercent / 100, color: full ? .red : id.color)
            if let reset = w.resetsAt {
                Text("Obnoví se \(reset.formatted(.dateTime.weekday(.wide).day().month().hour().minute().locale(Locale(identifier: "cs_CZ"))))").font(.caption).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// The provider's login page opens in the browser; Google is one of the choices there.
struct SignInButton: View {
    @ObservedObject var model: AppModel
    let id: ProviderID, title: String
    var body: some View {
        if model.signingIn == id {
            HStack {
                ProgressView().controlSize(.small)
                Text("Dokončete v prohlížeči").font(.callout).foregroundStyle(.secondary)
                Button("Zrušit") { model.cancelSignIn() }
            }
        } else { Button(title) { model.signIn(id) }.disabled(model.signingIn != nil || model.activeRun != nil) }
    }
}

struct SettingsView: View {
    @ObservedObject var model: AppModel
    let sections = ["Obecné","Modely a effort","Limity","Agent","Vývoj OnZy","Konektory","Oprávnění","Historie","Prompty a dovednosti","Hlas","Soukromí","Pokročilé"]
    let icons = ["gearshape","cpu","gauge","person.crop.circle","hammer","puzzlepiece","lock","clock","wand.and.stars","mic","hand.raised","slider.horizontal.3"]
    var body: some View {
        HStack(spacing:0) {
            List(selection:$model.preferences) {
                ForEach(sections.indices,id:\.self) { i in Label(sections[i],systemImage:icons[i]).tag(sections[i]) }
            }.listStyle(.sidebar).frame(width:215)
            Divider()
            VStack(alignment:.leading,spacing:0) {
                Text(model.preferences ?? sections[0]).font(.title2.bold()).padding()
                Form { content }.formStyle(.grouped)
            }
        }.frame(width:830,height:610)
    }
    @ViewBuilder private var content: some View {
        switch model.preferences {
        case "Modely a effort":
            Section {
                EffortPicker(model:model)
                PriorityPicker(model:model)
                Text("Claude / ChatGPT • kdo dělá závěrečnou kontrolu; když mu dojde limit, přepne se sám na druhého, i během rozpracované úlohy\nFree • přednostně bezplatné modely, placené s nižší spotřebou jen jako záloha, low\nMedium • bez bezplatných modelů, jen placené s nižší spotřebou tokenů (Sonnet, Haiku, Terra, Luna), medium\nHigh • jen Opus, Sonnet, Astra a Sol, high").font(.callout).foregroundStyle(.secondary)
                Toggle("Střídat souběžné modely",isOn:Binding(get:{model.settings.spreads},set:{model.settings.spread = $0}))
                Button("Vyzkoušet všechny modely") { model.checkAllModels() }.disabled(!model.canCheck)
            }
        case "Limity":
            Section {
                Text("Při využití 95 % se služba pozastaví. Vrací se po poklesu pod 90 % nebo po resetu. Automatická kontrola každých 5 minut.")
                ForEach(ProviderID.allCases) { id in ProviderBars(model:model,id:id) }
                Button("Obnovit limity") { model.refresh() }.disabled(model.refreshing)
            }
        case "Agent":
            Section {
                Toggle("Přístup k celému počítači do ukončení OnZy", isOn: $model.wholeMacAccess)
                Text(model.wholeMacAccess
                     ? "Každý úkol a příkaz vyžaduje souhlas. Snímek chrání pouze pracovní složku."
                     : "Úpravy projektu a běžné příkazy Terminálu a Gitu probíhají automaticky. Vybírejte jen důvěryhodné projekty.")
                Toggle("Ptát se při každém volání místního nástroje",isOn:Binding(get:{model.settings.confirmEveryTool == true},set:{model.settings.confirmEveryTool = $0}))
                Button("Zastavit (⌘.)") { model.cancel() }.disabled(model.activeRun == nil)
            }
        case "Vývoj OnZy":
            DevelopmentPanel(model:model)
        case "Konektory":
            Section {
                ForEach(Connector.allCases,id:\.self) { item in
                    Toggle(item.rawValue,isOn:Binding(get:{model.settings.enabled(item)},set:{ model.settings.enable(item,$0) }))
                }
            } footer: { Text("Místní konektory jsou dostupné vybranému agentovi. Prohlížeč funguje odděleně bez projektu. Systémové aplikace poskytují jen čtení.") }
            if model.settings.enabled(.mcp) {
                Section("MCP přes HTTPS") {
                    TextField("URL",text:Binding(get:{model.settings.mcpURL ?? ""},set:{model.settings.mcpURL = $0}))
                    HStack {
                        Button("Přihlásit přes OAuth") { model.authenticateMCP(false) }
                        Button("Odhlásit") { model.authenticateMCP(true) }
                        if model.mcpBusy { ProgressView().controlSize(.small) }
                    }.disabled(model.mcpBusy)
                    Text("Přihlašování zpracuje Codex, tokeny uloží do Klíčenky. Připojujte jen důvěryhodný server.")
                }
            }
        case "Oprávnění":
            Section {
                Text("Zakázané cesty • Klíčenka, ~/.ssh a ~/.gnupg. Spouštění příkazů a přístup k osobním údajům vyžadují souhlas.")
                Text("Rizika • čtení, zápis, spuštění, nevratná akce a zakázáno. Nevratné příkazy potvrzujete dvakrát.")
                Text("Pro práci s chráněnými daty povolte OnZy 0.3 v nastavení Úplný přístup k disku. Rozsah přístupu agenta vybíráte zvlášť pro každý úkol.")
                Button("Úplný přístup k disku…") {
                    NSWorkspace.shared.open(URL(string:"x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")!)
                }
                Button("Otevřít oprávnění macOS") { NSWorkspace.shared.open(URL(string:"x-apple.systempreferences:com.apple.preference.security?Privacy")!) }
            }
        case "Historie":
            Section("Složky") {
                Toggle("Sdílet kontext mezi složkami",isOn:Binding(get:{model.settings.sharesFolders},set:{model.settings.acrossFolders = $0}))
                Text(model.settings.sharesFolders
                     ? "Modely vidí všechny úkoly, i z jiných složek a mimo složky."
                     : "Modely vidí jen úkoly ve stejné složce. Úkol mimo složky zná jen vlastní konverzaci.")
                Text("Obsah souvisejících úkolů se posílá každému použitému modelu a čerpá tokeny. Úkoly s prohlížečem a ostatní úkoly se kvůli bezpečnosti nikdy nemíchají.")
            }
            Section {
                LabeledContent("Konverzace",value:String(model.threads.count))
                LabeledContent("Snímky zdrojů",value:"2 GB • 30 dní")
                Text("Změny lze vrátit u jednotlivých úkolů. Při překročení limitu se odstraní nejstarší snímky.")
                Button("Zobrazit data OnZy") { NSWorkspace.shared.open(Storage.root) }
                Button("Zobrazit audit") { NSWorkspace.shared.activateFileViewerSelecting([AgentAudit.file]) }
            }
        case "Prompty a dovednosti":
            Section {
                Toggle("Zobrazit panel promptů",isOn:Binding(get:{model.pane == .prompts},set:{model.pane = $0 ? .prompts : nil}))
                LabeledContent("Uložené prompty",value:String(model.prompts.count))
                ForEach(Skill.allCases) { skill in Button(skill.name) { model.toggle(skill) }.help(skill.hint) }
            }
        case "Hlas":
            Section {
                Text("Čeština • diktování vloží text bez odeslání. Pokud místní čeština chybí, přepis může probíhat přes servery Apple.")
                Button("Připravit místní češtinu") { model.voice.catchUp() }
                Toggle("Prásknout bičem při odeslání",isOn:Binding(get:{model.settings.cracksWhip},set:{model.settings.whip = $0}))
            }
        case "Soukromí":
            Section {
                Toggle("Hledat na Stack Overflow",isOn:Binding(get:{model.settings.searchesStackOverflow},set:{model.settings.stackOverflow = $0}))
                Text("Vyhledávání odešle obecný dotaz službě Stack Exchange. Fotky a data z konektorů mohou být součástí dotazu pro zvolený model.")
                ForEach(ProviderID.free) { Text($0.note) }
            }
        case "Pokročilé":
            Section {
                LabeledContent("Verze",value:"0.3")
                ForEach(ProviderID.allCases) { Text($0.tool) }
                Button("Vrátit výchozí nastavení") { var fresh = OnZyCore.Settings(); fresh.migrate(); model.settings = fresh; model.refresh() }
            }
        default:
            Section {
                ForEach(ProviderID.subscriptions) { id in LabeledContent(id.name) { account(id) } }
            } header: { Text("Předplatné") } footer: {
                Text("Přihlášení proběhne v prohlížeči na stránce služby, kde zvolíte Google. Změna účtu platí i pro Claude Code a Codex v Terminálu.").foregroundStyle(.secondary)
            }
            Section {
                ForEach(ProviderID.free) { id in
                    Toggle(isOn: Binding(get: { !model.settings.isOff(id) }, set: { model.setOff(id, !$0) })) {
                        Text(id.name)
                        Text(id.note)
                    }
                    if !model.settings.isOff(id), id != .local || model.statuses[id]?.state != .ready { LabeledContent("") { account(id) } }
                }
            } header: { Text("Zdarma") } footer: {
                Text("Dostávají jen text: úkol, předchozí zprávy a to, co se přečetlo z fotek. Samotné fotky, složky ani prohlížeč k nim nejdou.").foregroundStyle(.secondary)
            }
        }
    }
    @ViewBuilder private func account(_ id: ProviderID) -> some View {
        switch model.statuses[id]?.state {
        case .notInstalled: Button("Zkopírovat příkaz k instalaci") { model.copy(id.installCommand) }
        case .failed(let why) where id == .local: Text(why).foregroundStyle(.secondary)
        case .checking, nil: ProgressView().controlSize(.small)
        case .ready: SignInButton(model: model, id: id, title: "Přihlásit jiným účtem")
        default: SignInButton(model: model, id: id, title: id.signInTitle)
        }
    }
}

struct DevelopmentPanel: View {
    @ObservedObject var model: AppModel
    var body: some View {
        Section {
            Text(SelfDevelopment.project.path).font(.system(.callout, design:.monospaced)).textSelection(.enabled)
            Button("Vylepšit OnZy",systemImage:"wand.and.stars") {
                if model.improveOnZy() { NSApp.keyWindow?.close() }
            }
            Button("Spustit testy",systemImage:"checkmark.circle") { model.runDevelopment(.test) }
            Button("Sestavit novou verzi",systemImage:"hammer") { model.runDevelopment(.build) }
            Button("Obnovit předchozí verzi",systemImage:"arrow.uturn.backward") { model.runDevelopment(.restore) }
        } footer: {
            Text("Sestavení vytvoří novou aplikaci ve složce Aplikace uživatele. Obnova z Git mění zdroje. Pro jejich spuštění sestavte novou verzi.")
        }.disabled(model.developmentBusy)
        if let action = model.developmentAction {
            HStack {
                ProgressView().controlSize(.small)
                Text(action.rawValue)
                Spacer()
                Button("Zastavit") { model.stopDevelopment() }
            }
        }
        if !model.developmentResult.isEmpty {
            Section("Výsledek") {
                Text(model.developmentResult).font(.system(.caption,design:.monospaced)).textSelection(.enabled)
                if let url = model.builtApp {
                    Button("Ukázat ve Finderu") { NSWorkspace.shared.activateFileViewerSelecting([url]) }
                }
            }
        }
    }
}
