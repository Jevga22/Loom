import Foundation

struct MediaDustPlayback {
    enum Change: Equatable {
        case none
        case cut(opacity: Float)
        case fadeOut(duration: Double, stopsAfter: Double)
        case fadeIn(duration: Double)
    }

    static let revealDuration: Double = 0.3
    static let hideDuration: Double = 0.4

    private(set) var revealed = false
    private(set) var windowFrozen = false
    private(set) var generation: UInt64 = 0
    private var fadedOut = false

    var frozen: Bool { fadedOut || windowFrozen }

    mutating func freezeWindow(_ next: Bool) -> Bool {
        guard next != windowFrozen else { return false }
        windowFrozen = next
        return true
    }

    mutating func setRevealed(_ next: Bool, animated: Bool) -> Change {
        guard next != revealed else { return .none }
        revealed = next
        generation &+= 1
        guard animated else {
            fadedOut = next
            return .cut(opacity: next ? 0 : 1)
        }
        if next { return .fadeOut(duration: Self.revealDuration, stopsAfter: Self.revealDuration + 0.05) }
        fadedOut = false
        return .fadeIn(duration: Self.hideDuration)
    }

    mutating func fadeEnded(_ ended: UInt64) -> Bool {
        guard revealed, generation == ended else { return false }
        fadedOut = true
        return true
    }
}

enum MediaDustWander {
    static let stops = 35

    static func positions<Generator: RandomNumberGenerator>(in size: CGSize, share: CGFloat, using random: inout Generator) -> [CGPoint] {
        let dx = size.width * share
        let dy = size.height * share
        return (0 ..< stops).map { _ in
            CGPoint(x: dx < size.width - dx ? CGFloat.random(in: dx ..< (size.width - dx), using: &random) : size.width / 2,
                    y: dy < size.height - dy ? CGFloat.random(in: dy ..< (size.height - dy), using: &random) : size.height / 2)
        }
    }
}
