import Foundation
import LoomCore

enum LoomMediaScrollContainerPolicy {
    enum Insertion {
        case belowRaised, belowOverlay, top
    }

    static func insertion(raisedAttached: Bool, overlayAttached: Bool) -> Insertion {
        if raisedAttached { return .belowRaised }
        return overlayAttached ? .belowOverlay : .top
    }

    static func raisedCeiling(in planes: [LoomScrollPlane]) -> Int? {
        LoomScrollPlane.ceiling(of: .raised, in: planes)
    }

    static func plane(raised: Bool, overlay: Bool, above: Bool) -> LoomScrollPlane {
        if raised { return .raised }
        if overlay { return .overlay }
        return above ? .above : .media
    }

    static func follow(contentOrigin: CGPoint, contentSize: CGSize, currentFrame: CGRect) -> CGRect? {
        let frame = CGRect(origin: contentOrigin, size: contentSize)
        return frame == currentFrame ? nil : frame
    }

    static func allowsRaisedHost(isVerticalScroll: Bool, attached: Bool, mediaFollowsScroll: Bool, hostedViewsFollowScroll: Bool) -> Bool {
        isVerticalScroll && attached && (mediaFollowsScroll || hostedViewsFollowScroll)
    }
}
