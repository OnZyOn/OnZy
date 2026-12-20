import Foundation
import Testing
@testable import OnZyCore

@Test func waitsForAllLimitsOrTheShortOne() {
    let now = Date(), hour = now.addingTimeInterval(3600), week = now.addingTimeInterval(6 * 86400)
    func status(_ short: Double, _ long: Double, shortEnd: Date? = nil) -> ProviderStatus {
        ProviderStatus(state: .ready, windows: [LimitWindow(id: "primary", title: "5 hodin", usedPercent: short, resetsAt: shortEnd ?? hour),
                                                LimitWindow(id: "secondary", title: "Týden", usedPercent: long, resetsAt: week)])
    }
    let usual = status(100, 25)
    #expect(usual.windows.allSatisfy { $0.period != nil })
    #expect(usual.lowLimits(shortOnly: false, now: now) == week)
    #expect(usual.lowLimits(shortOnly: true, now: now) == hour)
    // The weekly limit does not matter until it is spent.
    #expect(status(50, 5).lowLimits(shortOnly: true, now: now) == hour)
    #expect(status(5, 60).lowLimits(shortOnly: true, now: now) == now)
    #expect(status(5, 60).lowLimits(shortOnly: false, now: now) == week)
    #expect(status(5, 5).lowLimits(shortOnly: false, now: now) == now)
    // A spent weekly limit blocks the task whatever the other says.
    #expect(status(5, 98).lowLimits(shortOnly: true, now: now) == week)
    // After the reset.
    #expect(usual.lowLimits(shortOnly: true, now: hour) == hour)
    let unknown = ProviderStatus(state: .ready, windows: [LimitWindow(id: "primary", title: "5 hodin", usedPercent: 50)])
    #expect(unknown.lowLimits(shortOnly: true, now: now) == nil && unknown.lowLimits(shortOnly: false, now: now) == nil)
    #expect(ProviderStatus(state: .ready).lowLimits(shortOnly: true, now: now) == nil)
}
