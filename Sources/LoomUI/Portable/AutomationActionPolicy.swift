import Foundation

enum AutomationActionPolicy {
    static func canSelect(isSegments: Bool, disabled: Bool, busy: Bool) -> Bool {
        isSegments && !disabled && !busy
    }

    static func pinShift(_ shifts: [CGFloat]) -> CGFloat { shifts.reduce(0, +) }

    static func canType(visible: Bool, disabled: Bool, isTextField: Bool, hasBindingOrChange: Bool) -> Bool {
        visible && !disabled && isTextField && hasBindingOrChange
    }
}
