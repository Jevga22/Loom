@_exported import enum LoomNavigation.HandlerPriority
@_exported import enum LoomNavigation.KeyHandlerResult
import LoomCore

enum NavigationKey: UInt16 {
    case commandBack = 33, submit = 36, escape = 53, back = 123, next = 124, pointerBack = 65533

    static func plain(inMainStack main: Bool) -> [NavigationKey] {
        (main ? [.escape, .submit, .back, .next] : [.escape]) + [.pointerBack]
    }

    func priority(inMainStack main: Bool, own: HandlerPriority) -> HandlerPriority {
        main && self == .escape ? .medium : own
    }
}

struct NavigationKeyRoute {
    let locked: Bool, covered: Bool, depth: Int

    private var early: KeyHandlerResult? { locked ? .invoked : covered ? .invokeNext : nil }

    func back(_ action: () -> KeyHandlerResult, goBack: () -> Void) -> KeyHandlerResult {
        if let early { return early }
        let result = action()
        guard result == .rejected else { return result }
        goBack()
        return depth > 1 ? .invoked : .rejected
    }

    func next(_ action: () -> KeyHandlerResult) -> KeyHandlerResult { early ?? action() }

    static func embedded(_ result: KeyHandlerResult, depth: Int, goBack: () -> Void) -> KeyHandlerResult {
        guard result == .rejected, depth > 1 else { return result }
        goBack()
        return .invoked
    }
}
