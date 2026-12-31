import Foundation

extension LoomRustSession {
    @discardableResult
    public func write(_ value: Value, to element: Element, storing stored: Value? = nil, directInput: Bool = false) -> Bool {
        if element.style.binding != nil {
            writeBinding(element, stored ?? value, newValue: value)
        } else if let action = element.style.onChange {
            perform(action: action, on: element, arguments: [value], directInput: directInput)
        } else {
            return false
        }
        return true
    }

    public func reportPage(of pager: Element, position: CGFloat, animated: Bool) {
        guard let action = pager.style.onPage else { return }
        perform(action: action, on: pager, arguments: [.double(Double(position)), .bool(animated)])
    }
}
