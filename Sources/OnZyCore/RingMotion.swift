import Foundation

/// Movement of one model's ring: drifts when idle, vibrates while the model works, harder the faster it writes.
public struct RingMotion: Sendable, Equatable {
    /// 0 at rest, about 0.35 while waiting for the first words, 1 at full speed.
    public private(set) var energy = 0.0
    public private(set) var drift: Double, beat = 0.0
    private var heat = 0.0
    private let seed: Double
    static let memory = 1.5, fullSpeed = 80.0, waiting = 0.35

    public init(seed: Int) { self.seed = Double(seed) * 2.399963; drift = self.seed }

    /// New output tokens. One big report (hidden reasoning arrives in lumps) must not shake the ring for long.
    public mutating func feed(_ tokens: Int) { heat = min(heat + Double(max(tokens, 0)), Self.fullSpeed * Self.memory * 2) }

    public mutating func advance(_ seconds: Double, working: Bool, voice: Double = 0) {
        let dt = min(max(seconds, 0), 0.1)
        heat *= exp(-dt / Self.memory)
        let speed = min(heat / Self.memory / Self.fullSpeed, 1)
        let target = max(voice, working ? Self.waiting + (1 - Self.waiting) * speed : 0)
        // Quick to start, slow to calm down.
        energy += (target - energy) * (1 - exp(-dt / (target > energy ? (voice > 0 ? 0.08 : 0.25) : voice > 0 ? 0.25 : 0.9)))
        // Integrated, so a change of speed never makes the ring jump.
        drift += dt * (0.35 + 0.5 * energy)
        beat += dt * (8 + 10 * energy)
    }

    /// Radius at an angle, relative to the resting circle.
    public func radius(_ a: Double) -> Double {
        1 + 0.07 * sin(1.7 * seed) + 0.060 * sin(2 * a + drift + seed) + 0.035 * sin(3 * a - 0.7 * drift + 2 * seed)
            + energy * (0.060 * sin(5 * a + 0.6 * drift) * sin(beat) + 0.040 * sin(8 * a - drift) * sin(1.37 * beat + seed))
    }
}
