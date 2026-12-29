@testable import LoomAudio

extension LoomAudioMixer {
    static let rampFrames = 256
}

struct LoomAudioRamp {
    private var current: Float
    private var target: Float
    private var step: Float = 0
    private var left = 0

    init(_ value: Float) { (current, target) = (value, value) }

    mutating func move(to value: Float) {
        guard value != target else { return }
        (target, left) = (value, LoomAudioMixer.rampFrames)
        step = (value - current) / Float(left)
    }

    mutating func next() -> Float {
        guard left > 0 else { return current }
        left -= 1
        current = left == 0 ? target : current + step
        return current
    }
}
