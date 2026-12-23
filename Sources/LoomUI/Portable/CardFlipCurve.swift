import Foundation
import LoomGeometry

public enum LoomCardFlipCurve {
    public static let duration: Double = 0.4
    public static let minimumScale: Double = 0.9
    public static let maximumShade: Double = 0.55
    public static let defaultSteps = 60

    public static func shade(at fraction: Double) -> Double {
        sin(fraction * .pi) * maximumShade
    }

    public static func scale(at fraction: Double) -> Double {
        1 - sin(fraction * .pi) * (1 - minimumScale)
    }

    public static func shadeValues(steps: Int = defaultSteps) -> [Double] {
        guard steps > 0 else { return [0] }
        return (0 ... steps).map { shade(at: Double($0) / Double(steps)) }
    }

    public static func scaleValues(steps: Int = defaultSteps) -> [Double] {
        guard steps > 0 else { return [1] }
        return (0 ... steps).map { scale(at: Double($0) / Double(steps)) }
    }

    public static func faceRotationAngles(isOutgoing: Bool) -> (from: Double, to: Double) {
        isOutgoing ? (0, .pi) : (-.pi, 0)
    }

    public static func restoredFrame(current: LoomRect, saved: LoomRect) -> LoomRect {
        let moved = current != LoomRect(origin: .zero, size: saved.size)
        return moved ? current : saved
    }
}
