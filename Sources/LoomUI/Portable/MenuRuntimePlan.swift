import Foundation
import LoomGeometry

public enum LoomMenuRuntimePlan {
    public static let minWidth: CGFloat = 100
    public static let clickMaxHeight: CGFloat = 600
    public static let hoverMaxHeight: CGFloat = 288
    public static let submenuDelay: Double = 0.157
    public static let submenuCancelDelay: Double = 0.1
    public static let searchReset: Double = 0.3
    public static let hoverDelay: Double = 0.5

    public static func maxHeight(isClick: Bool) -> CGFloat {
        isClick ? clickMaxHeight : hoverMaxHeight
    }

    public static func shouldToggleScrolls(current: Bool, next: Bool) -> Bool {
        current != next
    }
}
