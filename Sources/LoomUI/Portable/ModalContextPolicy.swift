import Foundation

final class ModalContextPolicy<Value> {
    private(set) var current: (() -> Value?)?

    func withSource<Result>(_ source: (() -> Value?)?, perform action: () throws -> Result) rethrows -> Result {
        let previous = current
        current = source
        defer { current = previous }
        return try action()
    }

    func withSource<Result>(host: AnyObject?, perform action: () throws -> Result) rethrows -> Result where Value: AnyObject {
        try withSource((host as? Value).map { view in { [weak view] in view } } ?? current, perform: action)
    }
}

extension InteractionContentAnchor {
    static func child<View>(_ index: Int, in children: [View]) -> View? {
        children.indices.contains(index) ? children[index] : nil
    }

    static func frame<Window>(in window: Window?, convert: (Window) -> CGRect?) -> CGRect? {
        guard let window, let rect = convert(window) else { return nil }
        return isValid(rect) ? rect : nil
    }

    static func resolve<Window>(in window: Window?, rect: @autoclosure () -> CGRect,
                                convert: (Window, CGRect) -> CGRect) -> CGRect? {
        frame(in: window) { window in
            let local = rect()
            return isValid(local) ? convert(window, local) : nil
        }
    }
}
