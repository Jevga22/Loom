import Foundation

enum RadialProgressPresentationPolicy {
    enum PartDisplayDecision: Equatable {
        case skip
        case renderImmediate(cached: Bool, nextDrawn: Bool)
        case setNeedsDisplay
    }

    static func layerFrame(diameter: CGFloat) -> CGRect {
        CGRect(x: 0, y: 0, width: diameter, height: diameter)
    }

    static func needsLayerReset(frame: CGRect, currentBox: CGRect, relayout: Bool) -> Bool {
        frame != currentBox || relayout
    }

    static func isResting(time: Double, horizon: Double) -> Bool { time >= horizon }

    static func partDisplayDecision(isSamePart: Bool, isFirst: Bool, resting: Bool, wasDrawn: Bool) -> PartDisplayDecision {
        if isSamePart { return .skip }
        let cached = resting || isFirst
        if cached || !wasDrawn { return .renderImmediate(cached: cached, nextDrawn: !cached) }
        return .setNeedsDisplay
    }
}
