import Foundation
import LoomCore
import LoomGeometry

public enum LoomSearchFieldControlPlan {
    public static let defaultImageScale: CGFloat = 2

    public static func bareInsets(stripWheel: Bool, leading: CGFloat, trailing: CGFloat) -> LoomSearchFieldLayout.BareInsets? {
        stripWheel ? LoomSearchFieldLayout.BareInsets(left: leading, right: trailing) : nil
    }

    public static func displayedBorderWidth(width: CGFloat, hasColor: Bool) -> CGFloat {
        hasColor ? width : 0
    }

    public static func shouldSubmit(submits: Bool, isSubmitCommand: Bool, hasHandler: Bool) -> Bool {
        submits && isSubmitCommand && hasHandler
    }

    public static func shouldClearQueryOnStateChange(isNone: Bool) -> Bool {
        isNone
    }

    public static func shouldReportFocus(isFocusState: Bool) -> Bool {
        isFocusState
    }
}
