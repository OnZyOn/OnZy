import OnZyCore
import SwiftUI

/// Kdy se zadání skutečně odešle.
enum Delay: Hashable {
    case immediate, hours(Int), belowTen, shortBelowTen
    var title: String {
        switch self {
        case .immediate: "Hned"
        case .hours(let h): "Za \(h) h"
        case .belowTen: "Až limity < 10 %"
        case .shortBelowTen: "Až alespoň jeden 5h limit < 10 %"
        }
    }
}

/// Zadání, které čeká na odeslání. Drží i to, v čem bylo napsáno.
struct DelayedStart {
    var text: String
    var photos: [URL]
    var thread: UUID?
    var folders: [URL]
    /// Složka úkolů, do které nový úkol patří.
    var group: UUID?
    var skill: Skill?
    var browser: Bool
    var delay: Delay
    /// Pevný čas startu; u „Až limity < 10 %“ nil, čas se odhaduje z limitů.
    var fire: Date?
}

/// Vpravo v řádku nad zadáním: svislá nabídka času, po odeslání štítek „Odloženo“ s odpočtem.
struct DelayControl: View {
    @ObservedObject var model: AppModel
    var body: some View {
        if let held = model.delayed {
            TimelineView(.periodic(from: .now, by: 1)) { tick in
                HStack(spacing: 6) {
                    Image(systemName: "clock")
                    Text("Odloženo").fontWeight(.semibold)
                    Text(countdown(held, tick.date)).monospacedDigit()
                    Button { model.cancelDelayed() } label: { Image(systemName: "xmark.circle.fill") }
                        .buttonStyle(.plain).accessibilityLabel("Zrušit odložený start")
                }
                .foregroundStyle(.orange).lineLimit(1)
                .help("Zadání se odešle samo. Mac a OnZy musí zůstat zapnuté. Klepnutím na křížek start zrušíte a text se vrátí do pole.")
            }
        } else {
            Menu {
                Picker("Odložený start", selection: $model.delay) {
                    Text("Hned").tag(Delay.immediate)
                    ForEach(1...12, id: \.self) { Text("Za \($0) h").tag(Delay.hours($0)) }
                    Text(Delay.belowTen.title).tag(Delay.belowTen)
                    Text(Delay.shortBelowTen.title).tag(Delay.shortBelowTen)
                }.pickerStyle(.inline).labelsHidden()
            } label: {
                Label(model.delay == Delay.immediate ? "Odložit" : model.delay.title, systemImage: "clock")
            }
            .menuStyle(.button).fixedSize()
            .help("Odložený start: zadání se odešle za zvolený čas, nebo až limity předplatných klesnou pod 10 %")
            .accessibilityLabel("Odložený start")
        }
    }
    private func countdown(_ held: DelayedStart, _ now: Date) -> String {
        guard let end = held.fire ?? model.delayEstimate(held.delay, now: now) else { return held.delay == .shortBelowTen ? "čeká na 5h limit pod 10 %" : "čeká na limity pod 10 %" }
        let seconds = Int(end.timeIntervalSince(now).rounded(.up))
        if seconds <= 0 { return "startuje…" }
        let clock = String(format: "%d:%02d:%02d", seconds / 3600, seconds % 3600 / 60, seconds % 60)
        return held.fire == nil ? "~" + clock : clock
    }
}
