import IOKit.pwr_mgt

/// Keeps the Mac from going to sleep on its own while switched on. Closing the lid, the power button
/// and a shutdown still work, and macOS lets go of it as soon as OnZy quits.
@MainActor final class KeepAwake {
    private var assertion: IOPMAssertionID?

    var isOn: Bool { assertion != nil }
    func set(_ on: Bool) {
        if on, assertion == nil {
            var id = IOPMAssertionID(0)
            if IOPMAssertionCreateWithName(kIOPMAssertPreventUserIdleSystemSleep as CFString, IOPMAssertionLevel(kIOPMAssertionLevelOn),
                                           "OnZy: zapnuto Nevypínat Mac" as CFString, &id) == kIOReturnSuccess { assertion = id }
        } else if !on, let id = assertion {
            IOPMAssertionRelease(id); assertion = nil
        }
    }
}
