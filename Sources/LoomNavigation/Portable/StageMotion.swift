import CLoomBridge
import Foundation

extension LoomStageUpdate {
    init(from model: Double, to target: Double, layer: Bool = true, running: Bool, shown: @autoclosure () -> Double?, duration: TimeInterval, animated: Bool) {
        self = loom_nav_slide(model, target, layer, running, running && layer ? shown() ?? model : model, duration, animated)
    }
}

typealias LoomHeaderRows = LoomHeaderStep

extension LoomHeaderStep {
    mutating func add(height: CGFloat, realHeight: CGFloat) -> CGFloat {
        self = loom_nav_header(reserved, bottom, height, realHeight)
        return top
    }
}
