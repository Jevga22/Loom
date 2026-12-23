import Foundation
import LoomGeometry

enum LoomPopoverAnchorPolicy {
    static let defaultCornerRadius: CGFloat = 10

    static func canPresent(
        hasParent: Bool,
        isDescendant: Bool,
        hasSuperview: Bool,
        hasAnchor: Bool,
        size: CGSize
    ) -> Bool {
        hasParent && !isDescendant && !hasSuperview && hasAnchor
            && size.width.isFinite && size.height.isFinite && size.width > 0 && size.height > 0
    }

    static func hasValidSourceWindow(sourceHasWindow: Bool, sameWindow: Bool) -> Bool {
        sourceHasWindow && sameWindow
    }

    static func clippedAnchor(_ rect: CGRect, bounds: CGRect) -> CGRect {
        rect.intersection(bounds)
    }
}
