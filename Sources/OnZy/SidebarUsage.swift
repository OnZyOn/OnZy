import OnZyCore
import SwiftUI

struct ModelUsageGroup: Identifiable {
    let name: String
    let providers: [ProviderID]
    let rows: [ModelTotal]
    let estimated: Bool

    var id: String { name }
    var total: Int { rows.reduce(0) { $0 + $1.usage.total } }
}

extension AppModel {
    var modelUsageGroups: [ModelUsageGroup] {
        let rows = modelRows(allModels, tokenTotals)
        func group(_ name: String, _ providers: [ProviderID]) -> ModelUsageGroup {
            // Keep past usage even when a service has since been switched off.
            ModelUsageGroup(name: name, providers: providers,
                            rows: rows.filter { providers.contains($0.model.provider) },
                            estimated: live.values.contains { providers.contains($0.model.provider) })
        }
        return [
            group("Claude", [.claude]),
            group("ChatGPT", [.chatgpt]),
            group("Free", [.gemini, .copilot]),
            group("Local", [.local])
        ]
    }
}

struct SidebarUsage: View {
    @ObservedObject var model: AppModel
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let groups = model.modelUsageGroups
        let sum = groups.reduce(0) { $0 + $1.total }
        VStack(spacing: 9) {
            header
            if model.modelsExpanded {
                // No ScrollView here: on macOS 27 its click targets are shifted, so nothing in it could be clicked.
                // When the details do not fit, the compact list (still clickable) is shown instead.
                ViewThatFits(in: .vertical) {
                    details(groups, sum: sum, limit: nil).fixedSize(horizontal: false, vertical: true)
                    details(groups, sum: sum, limit: 12).fixedSize(horizontal: false, vertical: true)
                    details(groups, sum: sum, limit: 8).fixedSize(horizontal: false, vertical: true)
                    details(groups, sum: sum, limit: 5).fixedSize(horizontal: false, vertical: true)
                    details(groups, sum: sum, limit: 3).fixedSize(horizontal: false, vertical: true)
                    details(groups, sum: sum, limit: 2).fixedSize(horizontal: false, vertical: true)
                    details(groups, sum: sum, limit: 1).fixedSize(horizontal: false, vertical: true)
                    compact(groups)
                }
            } else {
                compact(groups)
            }
            Divider()
            Button { model.showUsage.toggle() } label: {
                HStack {
                    Text("Tokeny celkem")
                    Spacer(minLength: 4)
                    TokenCount(value: sum, estimated: !model.live.isEmpty)
                }
                .font(.callout.weight(.medium))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Zobrazit podrobnosti o limitech a tokenech")
            .popover(isPresented: $model.showUsage, arrowEdge: .trailing) {
                UsagePanel(model: model).frame(width: 310, height: 560)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
        .overlay(alignment: .top) { Rectangle().fill(Theme.line).frame(height: 1) }
    }

    private func compact(_ groups: [ModelUsageGroup]) -> some View {
        VStack(spacing: 6) {
            ForEach(groups) { group in
                ProviderPopoverButton(model: model, key: "group " + group.name, providers: group.providers) { summary(group) }
            }
        }
    }

    private var header: some View {
        let action = model.modelsExpanded ? "Sbalit modely" : "Rozbalit modely"
        return HStack(spacing: 6) {
            Button { model.modelsExpanded.toggle() } label: {
                HStack(spacing: 4) {
                    Image(systemName: model.modelsExpanded ? "chevron.down" : "chevron.right")
                        .font(.caption.bold()).frame(width: 12)
                    Text("Modely").font(.headline)
                }
                .frame(minHeight: 22).contentShape(Rectangle())
            }
            .buttonStyle(.plain).help(action).accessibilityLabel(action)
            Spacer(minLength: 0)
            Menu {
                Picker("Období", selection: $model.period) {
                    ForEach(UsagePeriod.allCases) { Text($0.name).tag($0) }
                }.pickerStyle(.inline)
            } label: { Text(model.period.name) }
            .menuStyle(.borderlessButton).fixedSize().help("Období pro počítání tokenů")
            SettingsLink { Image(systemName: "gearshape") }
                .buttonStyle(.borderless).help("Nastavení").accessibilityLabel("Nastavení")
        }
    }

    private func summary(_ group: ModelUsageGroup) -> some View {
        HStack {
            Text(group.name)
            Spacer()
            TokenCount(value: group.total, estimated: group.estimated)
        }
        .font(.callout.weight(.semibold))
        .accessibilityElement(children: .combine)
    }

    private func details(_ groups: [ModelUsageGroup], sum: Int, limit: Int?) -> some View {
        VStack(spacing: 9) {
            ForEach(groups) { group in
                VStack(alignment: .leading, spacing: 3) {
                    ProviderPopoverButton(model: model, key: "group " + group.name, providers: group.providers) { summary(group) }
                    ForEach(group.providers) { id in
                        ProviderPopoverButton(model: model, key: "service " + id.name, providers: [id]) { service(id) }
                    }
                    ForEach(limit.map { Array(group.rows.prefix($0)) } ?? group.rows) { row in
                        ProviderPopoverButton(model: model, key: "model " + row.model.provider.name + " " + row.model.model, providers: [row.model.provider]) { tokens(row, of: sum) }
                    }
                    if let limit, group.rows.count > limit {
                        Button { model.showUsage = true } label: {
                            Text("+ \(group.rows.count - limit) dalších").frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).font(.caption).foregroundStyle(.secondary).help("Zobrazit všechny modely")
                    }
                }
            }
        }
    }

    /// Limits, or what to do to connect the service. A service without any model has only this row.
    @ViewBuilder private func service(_ id: ProviderID) -> some View {
        if model.settings.isOff(id) {
            HStack {
                Text(id.name).fontWeight(.semibold)
                Spacer()
                Text("Vypnuto").foregroundStyle(.secondary)
            }.font(.caption)
        } else {
            ProviderBars(model: model, id: id, sidebar: true).frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private func tokens(_ row: ModelTotal, of sum: Int) -> some View {
        let working = model.workingModels.contains { $0.covers(row.model) }
        let share = Int((Double(row.usage.total) / Double(max(sum, 1)) * 100).rounded())
        return HStack(spacing: 5) {
            Circle().fill(model.color(row.model, dark: scheme == .dark))
                .frame(width: working ? 8 : 6, height: working ? 8 : 6).frame(width: 8)
            Text(row.model.label).fixedSize(horizontal: false, vertical: true).help(row.model.model)
            Spacer(minLength: 0)
            TokenCount(value: row.usage.total, estimated: model.live.values.contains { $0.model == row.model })
                .fixedSize()
            Text(row.usage.total > 0 ? "\(share) %" : "").monospacedDigit()
                .foregroundStyle(.secondary).frame(width: 36, alignment: .trailing)
        }
        .font(.caption).foregroundStyle(row.usage.total > 0 ? .primary : .secondary)
        .accessibilityElement(children: .combine)
        .accessibilityHint(working ? "Právě pracuje" : "Počet tokenů a podíl na všech tokenech")
    }
}

/// Click opens limits and sign-in for the given services (e.g. connecting Copilot).
struct ProviderPopoverButton<Label: View>: View {
    @ObservedObject var model: AppModel
    let key: String
    let providers: [ProviderID]
    @ViewBuilder var label: () -> Label
    private var open: Binding<Bool> {
        Binding(get: { model.openLimits == key },
                set: { if $0 { model.openLimits = key } else if model.openLimits == key { model.openLimits = nil } })
    }

    var body: some View {
        Button { open.wrappedValue.toggle() } label: { label().contentShape(Rectangle()) }
            .buttonStyle(.plain)
            .help("Připojení a limity")
            .popover(isPresented: open, arrowEdge: .trailing) {
                VStack(alignment: .leading, spacing: 14) {
                    ForEach(providers) { id in
                        if model.settings.isOff(id) {
                            HStack {
                                Text(id.name).fontWeight(.semibold).foregroundStyle(id.color)
                                Spacer()
                                Button("Zapnout") { model.setOff(id, false) }
                            }
                        } else {
                            ProviderLimits(model: model, id: id, status: model.statuses[id] ?? .init(state: .checking))
                        }
                    }
                    Button("Obnovit stav") { model.refresh() }.disabled(model.refreshing)
                }
                .padding().frame(width: 310)
            }
    }
}
