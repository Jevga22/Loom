import Foundation

enum LoomMenuPointHostPolicy {
    static func canOpenAutomationMenu(isVisible: Bool, hasTarget: @autoclosure () -> Bool) -> Bool {
        isVisible && hasTarget()
    }

    static func selectsOpeningPressEvent(onPress: Bool) -> Bool {
        onPress
    }
}
