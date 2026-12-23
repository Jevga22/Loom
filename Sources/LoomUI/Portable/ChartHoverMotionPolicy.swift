import Foundation
import LoomCore

enum ChartPieHoverPolicy {
    static func shouldTick(animated: Bool, reduceMotion: @autoclosure () -> Bool) -> Bool {
        animated && !reduceMotion()
    }
}

enum ChartHoverClearPolicy {
    static func redrawPlot(_ type: ChartType) -> Bool {
        type == .bars || type == .stackedBars || type == .pie
    }
}

enum ChartMotionTickPolicy {
    case settle, startTicking, snap

    static func sync(animate: Bool, hasRenderedOnce: Bool, isMoving: @autoclosure () -> Bool) -> Self {
        if !animate || !hasRenderedOnce { return .settle }
        return isMoving() ? .startTicking : .snap
    }

    static func step(_ motion: inout ChartMotion, elapsed: Double, toward targetRange: ClosedRange<Double>,
                     pie: ChartMotion.PieHover?) -> Bool {
        motion.advance(by: elapsed, toward: targetRange, pie: pie)
        return !motion.isMoving(toward: targetRange, pie: pie)
    }
}
