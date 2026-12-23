import Foundation

enum LoomFrameDrivingPolicy {
    static let defaultDivisor = 1

    static func canDeferToFrames(supportsOS: Bool, isVisible: Bool) -> Bool {
        supportsOS && isVisible
    }

    static func shouldNoteSkippedFrame(framePeriod: Double?) -> Double? {
        guard let framePeriod, framePeriod > 0 else { return nil }
        return framePeriod
    }

    static func resolvedDivisor(_ divisor: Int?) -> Int {
        divisor ?? defaultDivisor
    }

    static func resolvedTransitions(_ transitions: Int?) -> Int {
        transitions ?? 0
    }

    static func isVisible(playbackActive: Bool, clockVisible: Bool?, ignoresOcclusionVisible: @autoclosure () -> Bool) -> Bool {
        guard playbackActive else { return false }
        return clockVisible ?? ignoresOcclusionVisible()
    }
}
