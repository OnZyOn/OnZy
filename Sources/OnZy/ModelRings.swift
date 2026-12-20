import OnZyCore
import SwiftUI

/// State of the animation. Not published: the timeline redraws the rings anyway.
@MainActor final class RingState {
    private var motions: [ModelRef: RingMotion] = [:]
    private var seen: [UUID: Int] = [:]
    private var last: Date?

    func feed(_ step: UUID, _ model: ModelRef, output: Int) {
        motions[model]?.feed(output - (seen[step] ?? 0))
        seen[step] = output
    }
    func forget(_ step: UUID) { seen[step] = nil }
    func advance(to now: Date, _ models: [ModelRef], working: Set<ModelRef>, voice: Double, still: Bool) -> [RingMotion] {
        let dt = last.map { now.timeIntervalSince($0) } ?? 0
        last = now
        return models.enumerated().map { i, model in
            var motion = motions[model] ?? RingMotion(seed: i)
            if !still { motion.advance(dt, working: working.contains(model), voice: voice) }
            motions[model] = motion
            return motion
        }
    }
}

extension AppModel {
    var allModels: [ModelRef] { ProviderID.allCases.flatMap(choices) }
    var workingModels: Set<ModelRef> {
        Set(activeRun?.steps.filter { $0.state == .running }.compactMap { step in step.model.flatMap { ref in allModels.first { $0.covers(ref) } } } ?? [])
    }
    /// Claude's models are warm, ChatGPT's run from green through blue to pink, the free ones are lime.
    func color(_ used: ModelRef, dark: Bool) -> Color {
        let family = used.provider.isFree ? ProviderID.free.flatMap(choices) : choices(used.provider)
        let i = Double(family.firstIndex { $0.covers(used) } ?? family.count), n = Double(max(family.count - 1, 1))
        let (from, width) = switch used.provider { case .claude: (0.02, 0.12); case .chatgpt: (0.42, 0.48); default: (0.19, 0.17) }
        let hue = from + width * min(i / n, 1)
        return Color(hue: hue, saturation: dark ? 0.66 : 0.80, brightness: dark ? 1 : 0.78)
    }
}

/// One ring per model. Whoever works vibrates; while listening they all follow the voice.
struct ModelRings: View {
    @ObservedObject var model: AppModel
    var listening = false
    let size: CGFloat
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var still
    var body: some View {
        let models = model.allModels, working = model.workingModels, dark = scheme == .dark
        let colors = models.map { model.color($0, dark: dark) }
        TimelineView(.animation(minimumInterval: working.isEmpty && !listening ? 1.0 / 20 : 1.0 / 60, paused: still)) { time in
            Canvas { context, area in
                let motions = model.rings.advance(to: time.date, models, working: working, voice: listening ? model.voice.level : 0, still: still)
                let base = min(area.width, area.height) * 0.37, line = max(0.7, size / 170)
                // Small rings overlap almost everywhere; adding their light up would leave only white.
                let small = size < 100
                if dark, !small { context.blendMode = .plusLighter }
                let calm = working.isEmpty && motions.allSatisfy { $0.energy < 0.02 }, points = calm ? 72 : 144
                let passes = small ? [(1.0, 0.9)] : calm ? [(5.0, 0.08), (1.0, 0.75)] : [(8.0, 0.06), (3.2, 0.12), (1.0, 0.85)]
                for (i, motion) in motions.enumerated() {
                    var path = Path()
                    for step in 0..<points {
                        let a = Double(step) / Double(points) * 2 * .pi, r = base * motion.radius(a)
                        let p = CGPoint(x: area.width / 2 + r * cos(a), y: area.height / 2 + r * sin(a))
                        if step == 0 { path.move(to: p) } else { path.addLine(to: p) }
                    }
                    path.closeSubpath()
                    let active = working.contains(models[i])
                    let strength = still ? (active || listening ? 1 : 0.25) : working.isEmpty || listening ? max(0.75, motion.energy) : 0.22 + 0.78 * min(motion.energy * 2, 1)
                    let width = line * (1 + 1.4 * (still ? (active ? 1 : 0) : motion.energy))
                    for (spread, alpha) in passes {
                        context.stroke(path, with: .color(colors[i].opacity(alpha * strength)), style: StrokeStyle(lineWidth: width * spread, lineJoin: .round))
                    }
                }
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Bottom of the right column: the rings and the names of the models at work.
struct RingPanel: View {
    @ObservedObject var model: AppModel
    @ObservedObject var voice: Voice
    @Environment(\.colorScheme) private var scheme
    var body: some View {
        let working = model.allModels.filter(model.workingModels.contains)
        VStack(spacing: 2) {
            RingButton(model: model, voice: voice, size: 190)
            HStack(spacing: 10) {
                if let caption = voice.caption {
                    Text(caption)
                    if voice.state != .idle { Button("Zrušit") { voice.cancel() }.buttonStyle(.borderless) }
                } else if working.isEmpty { Text("Klepněte a mluvte").foregroundStyle(.secondary) } else { ForEach(working) { Text($0.label).foregroundStyle(model.color($0, dark: scheme == .dark)) } }
            }
            .font(.callout.weight(.medium)).lineLimit(1).minimumScaleFactor(0.7).frame(height: 18).padding(.horizontal, 10)
        }
        .padding(.bottom, 12).frame(maxWidth: .infinity)
    }
}
