import LoomCore

struct ScreenFocus {
    private var memories: [ObjectIdentifier: LoomFocusReturn] = [:]

    var count: Int { memories.count }

    mutating func remember(_ focus: LoomFocusReturn, for screen: AnyObject, page: LoomHost) {
        guard focus.isField(of: page) else { return }
        memories[ObjectIdentifier(screen)] = focus
    }

    mutating func forget(_ screen: AnyObject) { memories.removeValue(forKey: ObjectIdentifier(screen)) }

    mutating func take(for screen: AnyObject, page: LoomHost, in window: LoomHostWindow) -> LoomFocusTarget? {
        memories.removeValue(forKey: ObjectIdentifier(screen))?.target(in: window) { $0.isInside(page) }
    }
}
