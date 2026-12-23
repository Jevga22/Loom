import Foundation
import LoomCore
import LoomGeometry

struct LoomTokenMotion: Equatable {
    enum Move: Equatable { case jump, slide, spring }

    static let ease = LoomCurve(kind: .timing("easeOut"), duration: 0.2, delay: 0)
    static let shrink = LoomCurve(kind: .timing("easeIn"), duration: 0.2, delay: 0)
    static let spring = LoomCurve(kind: .spring(mass: 1, stiffness: 420, damping: 30), duration: 0, delay: 0)

    let move: Move
    let fadesIn: Bool
    let pops: Bool

    init(isNew: Bool, animated: Bool, reducesMotion: Bool) {
        fadesIn = animated && isNew
        pops = fadesIn && !reducesMotion
        move = !animated || isNew ? .jump : reducesMotion ? .slide : .spring
    }

    static func popped(_ size: CGSize) -> LoomTransform3D {
        .scale(0.6, about: CGPoint(x: size.width / 2, y: size.height / 2))
    }
}

struct LoomCodeDigitMotion {
    static let ease = LoomCurve(kind: .timing("easeOut"), duration: 0.2, delay: 0)
    static let spring = LoomCurve(kind: .spring(mass: 5, stiffness: 900, damping: 88), duration: 0.2, delay: 0)
    private static let top: CGFloat = 7, rise: CGFloat = 5

    let frame: CGRect
    private let pivot: PixelPivot

    init(size: CGSize, scale: CGFloat) {
        frame = CGRect(x: ((LoomCodeCells.side - size.width) / 2).rounded(), y: Self.top, width: size.width, height: size.height)
        pivot = PixelPivot(size: size, scale: scale)
    }

    var start: CGPoint { CGPoint(x: frame.minX, y: frame.minY + Self.rise) }
    var small: LoomTransform3D { pivot.scaled(0.1) }
    var full: LoomTransform3D { pivot.scaled(1) }
    var gone: LoomTransform3D { pivot.scaled(0.01) }

    static func springSpeed(settling: Double) -> Float { Float(settling / spring.duration) }
}
