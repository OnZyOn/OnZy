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
    var body: some View {
        Form {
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
            Section {
                Toggle(isOn: Binding(get: { model.settings.spreads }, set: { model.settings.spread = $0 })) {
                    Text("Střídat modely, bezplatné napřed")
                    Text("Běžné kroky dostávají bezplatné modely, náročné modely z předplatného. Každý přijde na řadu.")
                }
                LabeledContent("Malý úkol pro každý model") {
                    Button("Vyzkoušet všechny modely") { model.checkAllModels() }.disabled(!model.canCheck)
                }
            } header: { Text("Využití modelů") }
            Section {
                Toggle(isOn: Binding(get: { model.settings.searchesStackOverflow }, set: { model.settings.stackOverflow = $0 })) {
                    Text("Stack Overflow")
                    Text("U programování OnZy vyhledá hotové odpovědi. Na web jde jen krátký obecný dotaz, hledání nestojí tokeny.")
                }
            } header: { Text("Zdroje informací") }
            Section {
                ForEach(model.settings.spreads ? [Role.photos, .review] : Role.settable) { role in
                    LabeledContent(role.name) {
                        HStack { picker(role, 0); Text("záloha").foregroundStyle(.secondary); picker(role, 1) }
                    }
                }
            } header: { Text("Který model dělá co") } footer: {
                Text((model.settings.spreads ? "Ostatní práce se střídá mezi modely. " : "") + "Záloha nastoupí, když první model není dostupný, selže nebo mu dochází limit.").foregroundStyle(.secondary)
            }
            Section {
                Slider(value: $model.settings.limitThreshold, in: 50...95, step: 5) { Text("Šetřit od \(Int(model.settings.limitThreshold)) % limitu") }
            } footer: { Text("Model, jehož limit dosáhne této hranice, už nedostane další krok.").foregroundStyle(.secondary) }
            Toggle("Prásknout bičem při odeslání", isOn: Binding(get: { model.settings.cracksWhip }, set: { model.settings.whip = $0; if $0 { model.crackWhip() } }))
            Button("Vrátit výchozí nastavení") { model.settings = .init() }
        }
        .formStyle(.grouped).frame(width: 600, height: 660)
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
    private func picker(_ role: Role, _ index: Int) -> some View {
        let current = model.settings.models(for: role)
        let value = current.indices.contains(index) ? current[index] : current[0]
        var options = (role == .photos ? ProviderID.subscriptions : ProviderID.allCases).flatMap(model.choices)
        if !options.contains(value) { options.append(value) }
        return Picker(index == 0 ? "První volba" : "Záloha", selection: Binding(get: { value }, set: { new in
            var list = current
            if list.indices.contains(index) { list[index] = new } else { list.append(new) }
            model.settings.routing[role.rawValue] = list
        })) { ForEach(options) { Text($0.label).tag($0) } }.labelsHidden().frame(width: 150)
    }
}
