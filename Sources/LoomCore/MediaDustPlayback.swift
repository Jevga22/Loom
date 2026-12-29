import CLoomBridge
import Foundation

public typealias MediaDustPlayback = LoomDustPlayback

extension LoomDustPlayback {
    package enum Change: Equatable {
        case none
        case cut(opacity: Float)
        case fadeOut(duration: Double, stopsAfter: Double)
        case fadeIn(duration: Double)
    }

    package var frozen: Bool { loom_dust_frozen(self) }

    private mutating func update(_ action: UInt8, _ value: Bool, _ animated: Bool = false, _ generation: UInt64 = 0) -> LoomDustDecision {
        let step = loom_dust_change(self, action, value, animated, generation)
        self = step.state
        return step
    }

    package mutating func freezeWindow(_ next: Bool) -> Bool { update(0, next).kind != 0 }

    package mutating func setRevealed(_ next: Bool, animated: Bool) -> Change {
        let step = update(1, next, animated)
        switch step.kind {
        case 1: return .cut(opacity: step.opacity)
        case 2: return .fadeOut(duration: step.duration, stopsAfter: step.until)
        case 3: return .fadeIn(duration: step.duration)
        default: return .none
        }
    }

    package mutating func fadeEnded(_ ended: UInt64) -> Bool { update(2, false, false, ended).kind != 0 }
}

package enum MediaDustWander {
    package static let stops = 35

    package static func positions<Generator: RandomNumberGenerator>(in size: CGSize, share: CGFloat, using random: inout Generator) -> [CGPoint] {
        let dx = size.width * share
        let dy = size.height * share
        return (0 ..< stops).map { _ in
            CGPoint(x: dx < size.width - dx ? CGFloat.random(in: dx ..< (size.width - dx), using: &random) : size.width / 2,
                    y: dy < size.height - dy ? CGFloat.random(in: dy ..< (size.height - dy), using: &random) : size.height / 2)
        }
    }
}
