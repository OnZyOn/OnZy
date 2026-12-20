import AVFoundation
import Foundation
import Network
import Speech

/// Speech to text on this Mac. Until Apple's Czech model is downloaded, Apple's servers do it instead.
public enum Dictation {
    public enum Engine: Sendable { case onDevice, online }
    private static func transcriber(_ locale: Locale) async throws -> DictationTranscriber {
        guard let supported = await DictationTranscriber.supportedLocale(equivalentTo: locale) else { throw ProviderError("Tento Mac neumí přepisovat řeč v jazyce \(locale.identifier).") }
        return DictationTranscriber(locale: supported, preset: .progressiveLongDictation)
    }
    /// Downloads Apple's language model when it is missing, reporting how much is done (0 to 1).
    /// macOS puts the download off on a metered connection (a personal hotspot) without saying so; then, and when
    /// the download stops moving, the servers take over and the download is left to finish on its own.
    public static func prepare(_ locale: Locale, downloading: @Sendable (Double) async -> Void) async throws -> Engine {
        guard let request = try await AssetInventory.assetInstallationRequest(supporting: [try await transcriber(locale)]) else { return .onDevice }
        let outcome = Outcome()
        // On its own, because a stuck download does not react to being cancelled.
        Task { do { try await request.downloadAndInstall(); outcome.value = .success(()) } catch { outcome.value = .failure(error) } }
        guard await !isMetered() else { return .online }
        do { try await wait(outcome, patience: 30, progress: { request.progress.fractionCompleted }, report: downloading) }
        catch is CancellationError { throw CancellationError() }
        catch { return .online }
        return .onDevice
    }
    /// Finishes a download the user once asked for, quietly and only when the connection allows it.
    public static func catchUp(_ locale: Locale) async {
        guard let supported = await DictationTranscriber.supportedLocale(equivalentTo: locale), await AssetInventory.reservedLocales.contains(where: { $0.identifier == supported.identifier }) else { return }
        _ = try? await prepare(locale) { _ in }
    }

    final class Outcome: @unchecked Sendable {
        private let lock = NSLock()
        private var stored: Result<Void, Error>?
        var value: Result<Void, Error>? { get { lock.withLock { stored } } set { lock.withLock { stored = newValue } } }
    }
    static func wait(_ outcome: Outcome, patience: TimeInterval, progress: () -> Double, report: (Double) async -> Void) async throws {
        var last = -1.0, moved = Date()
        while true {
            if let result = outcome.value { return try result.get() }
            let now = progress()
            if now != last { last = now; moved = Date(); await report(now) }
            if Date().timeIntervalSince(moved) > patience { throw ProviderError("Stahování češtiny se zastavilo. Zkontrolujte připojení k internetu a klepněte na kolo znovu.") }
            try await Task.sleep(for: .milliseconds(200))
        }
    }
    /// A personal hotspot, a mobile connection or Low Data Mode.
    static func isMetered() async -> Bool {
        let monitor = NWPathMonitor()
        defer { monitor.cancel() }
        for await path in monitor { return path.isExpensive || path.isConstrained }
        return false
    }
    public static func format(_ locale: Locale) async throws -> AVAudioFormat {
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [try await transcriber(locale)]) else { throw ProviderError("Přepis řeči není připravený.") }
        return format
    }
    /// The whole text so far, again after every change. Ends once the sound has ended and everything is written.
    public static func transcribe(_ audio: AsyncStream<AnalyzerInput>, _ locale: Locale) -> AsyncThrowingStream<String, Error> {
        AsyncThrowingStream { out in
            let work = Task {
                do {
                    let transcriber = try await transcriber(locale), analyzer = SpeechAnalyzer(modules: [transcriber])
                    try await withTaskCancellationHandler {
                        async let last = analyzer.analyzeSequence(audio)
                        async let written: Void = {
                            var done = ""
                            for try await result in transcriber.results {
                                let text = String(result.text.characters)
                                out.yield((done + text).trimmingCharacters(in: .whitespacesAndNewlines))
                                if result.isFinal { done += text }
                            }
                        }()
                        if let end = try await last { try await analyzer.finalizeAndFinish(through: end) } else { await analyzer.cancelAndFinishNow() }
                        try await written
                    } onCancel: { Task { await analyzer.cancelAndFinishNow() } }
                    out.finish()
                } catch { out.finish(throwing: error) }
            }
            out.onTermination = { _ in work.cancel() }
        }
    }
}

/// Apple's server recognizer, for as long as the language is not on this Mac.
public final class OnlineRecognition: @unchecked Sendable {
    let recognizer: SFSpeechRecognizer
    let request = SFSpeechAudioBufferRecognitionRequest()
    init(_ recognizer: SFSpeechRecognizer) {
        self.recognizer = recognizer
        request.shouldReportPartialResults = true
        request.addsPunctuation = true
    }
}

extension Dictation {
    public static func online(_ locale: Locale) async throws -> OnlineRecognition {
        let allowed = await withCheckedContinuation { done in SFSpeechRecognizer.requestAuthorization { done.resume(returning: $0) } }
        guard allowed == .authorized else {
            throw ProviderError("OnZy nemá povolené rozpoznávání řeči. Povolte ho v Nastavení systému, Soukromí a zabezpečení, Rozpoznávání řeči.")
        }
        guard let recognizer = SFSpeechRecognizer(locale: locale), recognizer.isAvailable else {
            throw ProviderError("Přepis přes internet teď není dostupný. Zkontrolujte připojení, nebo připojte Mac k Wi-Fi, aby se stáhla čeština.")
        }
        return OnlineRecognition(recognizer)
    }
    /// The whole text so far, again after every change. Ends once the sound has ended and everything is written.
    public static func transcribe(_ online: OnlineRecognition) -> AsyncThrowingStream<String, Error> {
        AsyncThrowingStream { out in
            let task = online.recognizer.recognitionTask(with: online.request) { result, error in
                if let result {
                    out.yield(result.bestTranscription.formattedString)
                    if result.isFinal { out.finish() }
                } else if let error {
                    // Silence is not a failure: nothing was heard.
                    if Self.isSilence(error) { out.finish() }
                    else { out.finish(throwing: error) }
                }
            }
            out.onTermination = { _ in task.finish() }
        }
    }
    static func isSilence(_ error: Error) -> Bool {
        let e = error as NSError
        // 203 is "Empty recognition": the servers heard no words.
        return (e.domain == "kAFAssistantErrorDomain" && [203, 1110].contains(e.code)) || e.domain == "kLSRErrorDomain" && e.code == 301
    }
}

/// Converts sound to the format the recognizer wants.
public final class Resampler: @unchecked Sendable {
    private let converter: AVAudioConverter, target: AVAudioFormat
    public init(from source: AVAudioFormat, to target: AVAudioFormat) throws {
        guard source.sampleRate > 0, let c = AVAudioConverter(from: source, to: target) else { throw ProviderError("Mikrofon není k dispozici.") }
        c.primeMethod = .none
        converter = c; self.target = target
    }
    public func convert(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        let room = AVAudioFrameCount(Double(buffer.frameLength) * target.sampleRate / buffer.format.sampleRate) + 32
        guard let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: room) else { return nil }
        var given = false
        let status = converter.convert(to: out, error: nil) { _, state in
            state.pointee = given ? .noDataNow : .haveData
            defer { given = true }
            return given ? nil : buffer
        }
        return status == .error || out.frameLength == 0 ? nil : out
    }
}

/// The microphone as a stream for the recognizer, plus how loud it is right now (0 to 1).
public final class Microphone: @unchecked Sendable {
    public let audio: AsyncStream<AnalyzerInput>
    private let feed: AsyncStream<AnalyzerInput>.Continuation
    private let engine = AVAudioEngine(), lock = NSLock()
    private var loudness = 0.0, stopped = false
    private var online: OnlineRecognition?
    public var level: Double { lock.withLock { loudness } }

    public init() { (audio, feed) = AsyncStream.makeStream() }
    public func start(_ target: AVAudioFormat) throws {
        let source = engine.inputNode.outputFormat(forBus: 0)
        let resampler = try Resampler(from: source, to: target)
        try listen(source) { [feed] buffer in if let converted = resampler.convert(buffer) { feed.yield(AnalyzerInput(buffer: converted)) } }
    }
    /// For the server recognizer, which takes the sound as it comes.
    public func start(_ online: OnlineRecognition) throws {
        let source = engine.inputNode.outputFormat(forBus: 0)
        guard source.sampleRate > 0 else { throw ProviderError("Mikrofon není k dispozici.") }
        lock.withLock { self.online = online }
        // Apple's servers take 16 kHz speech more reliably than the microphone's own 48 kHz floats.
        guard let speech = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: true) else { throw ProviderError("Mikrofon není k dispozici.") }
        let resampler = try Resampler(from: source, to: speech)
        try listen(source) { buffer in if let converted = resampler.convert(buffer) { online.request.append(converted) } }
    }
    private func listen(_ source: AVAudioFormat, _ use: @escaping (AVAudioPCMBuffer) -> Void) throws {
        engine.inputNode.installTap(onBus: 0, bufferSize: 2048, format: source) { [weak self] buffer, _ in
            guard let self else { return }
            let now = Self.level(buffer)
            self.lock.withLock { self.loudness += (now - self.loudness) * (now > self.loudness ? 0.6 : 0.2) }
            use(buffer)
        }
        engine.prepare()
        try engine.start()
    }
    public func stop() {
        guard !lock.withLock({ defer { stopped = true }; return stopped }) else { return }
        engine.inputNode.removeTap(onBus: 0); engine.stop(); feed.finish()
        lock.withLock { online }?.request.endAudio()
    }
    static func level(_ buffer: AVAudioPCMBuffer) -> Double {
        guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return 0 }
        var sum: Float = 0
        for i in 0..<Int(buffer.frameLength) { sum += samples[i] * samples[i] }
        let decibels = 10 * log10(Double(sum) / Double(buffer.frameLength) + 1e-10)
        return min(max((decibels + 50) / 35, 0), 1)
    }
}

/// Decides when the person has finished speaking: the text has stopped changing.
public struct EndOfSpeech: Sendable {
    static let patience = 8.0
    /// Over the internet the text arrives in bigger, slower pieces, so a pause there has to be longer.
    private let pause: TimeInterval
    private var text = "", changed: Date
    public init(now: Date = Date(), online: Bool = false) { changed = now; pause = online ? 3.5 : 2.0 }
    public mutating func heard(_ new: String, now: Date = Date()) { if new != text { text = new; changed = now } }
    public func isOver(now: Date = Date()) -> Bool { now.timeIntervalSince(changed) > (text.isEmpty ? Self.patience : pause) }
}
