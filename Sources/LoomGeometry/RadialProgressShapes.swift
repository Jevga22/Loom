import Foundation

public struct RadialProgressCheckmark {
    public let tip: LoomPoint
    public let corner: LoomPoint
    public let start: LoomPoint
    public let lineWidth: CGFloat

    public init(diameter: CGFloat) {
        let small = diameter < 36
        let start = LoomPoint(x: diameter / 2 - (small ? 7 : 10), y: diameter / 2 + 1)
        let down = small ? LoomPoint(x: 4.5, y: 4.5) : LoomPoint(x: 7, y: 7)
        let up = small ? LoomPoint(x: 10, y: -11) : LoomPoint(x: 15, y: -16)
        let reach: CGFloat = (1 - 0.33) * 1.5
        self.start = start
        self.corner = LoomPoint(x: start.x + down.x, y: start.y + down.y)
        self.tip = LoomPoint(x: start.x + down.x + up.x * reach, y: start.y + down.y + up.y * reach)
        self.lineWidth = abs(diameter - 32) < 0.1 ? 2 : 2.5
    }
}

public enum RadialProgressPlayShape {
    public enum Step {
        case line(to: LoomPoint)
        case curve(to: LoomPoint, control1: LoomPoint, control2: LoomPoint)
    }

    public static let size = LoomSize(width: 15, height: 18)
    public static let start = LoomPoint(x: 1.71891969, y: 0.209353049)
    public static let steps: [Step] = [
        .curve(to: LoomPoint(x: 0, y: 1.18800046), control1: LoomPoint(x: 0.769586558, y: -0.350676705), control2: LoomPoint(x: 0, y: 0.0908839327)),
        .line(to: LoomPoint(x: 0, y: 16.8564753)),
        .curve(to: LoomPoint(x: 1.67393713, y: 17.7519379), control1: LoomPoint(x: 0, y: 17.9569971), control2: LoomPoint(x: 0.750549162, y: 18.357187)),
        .line(to: LoomPoint(x: 14.1073836, y: 9.60224049)),
        .curve(to: LoomPoint(x: 14.062401, y: 7.49100858), control1: LoomPoint(x: 15.0318735, y: 8.99626906), control2: LoomPoint(x: 15.0094718, y: 8.04970371)),
        .line(to: start),
    ]

    public static func origin(diameter: CGFloat) -> LoomPoint {
        LoomPoint(x: (diameter - size.width) / 2 + 1.5, y: (diameter - size.height) / 2)
    }

    public static func scale(diameter: CGFloat) -> CGFloat {
        diameter < 40 ? diameter / 50 : 1
    }
}

public extension RadialProgressGlyphGeometry {
    static func iconFrame(diameter: CGFloat, size: CGSize, offset: CGPoint) -> CGRect {
        CGRect(x: ((diameter - size.width) / 2).rounded() + offset.x, y: ((diameter - size.height) / 2).rounded() + offset.y, width: size.width, height: size.height)
    }
}
