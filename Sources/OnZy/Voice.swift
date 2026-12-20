import AVFoundation
import OnZyCore
import SwiftUI

/// Tap, speak, and after a pause the message is sent.
@MainActor final class Voice: ObservableObject {
    enum State { case idle, preparing, downloading, listening, finishing }
    @Published private(set) var state = State.idle
    @Published private(set) var note: String?
    @Published private var downloaded = 0.0
    @Published private var online = false
    private var microphone: Microphone?
    private var job: Task<Void, Never>?
    private var end = EndOfSpeech()
    private static let locale = Locale(identifier: "cs-CZ")

    var level: Double { state == .listening ? 0.15 + 0.85 * (microphone?.level ?? 0) : 0 }
    var caption: String? {
        switch state {
        case .idle: note
        case .preparing: "Připravuji přepis…"
        case .downloading: "Stahuji češtinu pro přepis, \(Int(downloaded * 100)) %"
        case .listening: online ? "Poslouchám, přepis přes internet…" : "Poslouchám…"
        case .finishing: "Dopisuji…"
        }
    }

    func catchUp() { Task { await Dictation.catchUp(Self.locale) } }
    func tap(_ model: AppModel) {
        switch state {
        case .idle: start(model)
        case .listening: finish()
        case .preparing, .downloading, .finishing: cancel()
        }
    }
    func cancel() { job?.cancel(); microphone?.stop() }
    private func finish() { if state == .listening { state = .finishing; microphone?.stop() } }

    private func start(_ model: AppModel) {
        state = .preparing; note = nil
        let before = model.draft, microphone = Microphone()
        self.microphone = microphone
        job = Task {
            var heard = ""
            do {
                // First the language: without it there is no reason to ask for the microphone.
                let engine = try await Dictation.prepare(Self.locale) { done in await MainActor.run { if !Task.isCancelled { self.state = .downloading; self.downloaded = done } } }
                state = .preparing
                guard await AVCaptureDevice.requestAccess(for: .audio) else {
                    throw ProviderError("OnZy nemá přístup k mikrofonu. Povolte ho v Nastavení systému, Soukromí a zabezpečení, Mikrofon.")
                }
                let words: AsyncThrowingStream<String, Error>
                if engine == .onDevice {
                    let format = try await Dictation.format(Self.locale)
                    try Task.checkCancellation()
                    try microphone.start(format)
                    words = Dictation.transcribe(microphone.audio, Self.locale)
                } else {
                    let recognition = try await Dictation.online(Self.locale)
                    try Task.checkCancellation()
                    try microphone.start(recognition)
                    words = Dictation.transcribe(recognition)
                }
                online = engine == .online
                state = .listening; end = EndOfSpeech(online: online)
                let watch = Task {
                    while !Task.isCancelled, !end.isOver() { try? await Task.sleep(for: .milliseconds(150)) }
                    if !Task.isCancelled { finish() }
                }
                defer { watch.cancel() }
                for try await text in words {
                    heard = text; end.heard(text)
                    model.draft = before.isEmpty ? text : before + " " + text
                }
                try Task.checkCancellation()
                if heard.isEmpty { note = "Nic jsem nezachytil" }
            } catch {
                if Task.isCancelled || error is CancellationError { if !heard.isEmpty { model.draft = before }; heard = "" }
                else { heard = ""; model.problem = error.localizedDescription }
            }
            microphone.stop()
            self.microphone = nil; state = .idle
            // With another task running the text simply waits in the message field.
            if !heard.isEmpty { model.start() }
        }
    }
}

/// The rings as a microphone button.
struct RingButton: View {
    @ObservedObject var model: AppModel
    @ObservedObject var voice: Voice
    let size: CGFloat
    var body: some View {
        Button { voice.tap(model) } label: { ModelRings(model: model, listening: voice.state == .listening, size: size).contentShape(Circle()) }
            .buttonStyle(.plain)
            .help(help)
            .accessibilityLabel(voice.state == .idle ? "Mluvit" : voice.state == .listening ? "Dokončit a odeslat" : "Zrušit")
            .accessibilityValue(voice.caption ?? "")
    }
    private var help: String {
        let working = model.allModels.filter(model.workingModels.contains).map(\.label).joined(separator: ", ")
        return voice.state == .listening ? "Klepnutím dokončíte a odešlete" : "Klepněte a mluvte" + (working.isEmpty ? "" : ". Pracuje \(working)")
    }
}
