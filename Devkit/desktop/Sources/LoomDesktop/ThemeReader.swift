import LoomCore

final class ThemeListeners {
    private var listeners: [Int: () -> Void] = [:]
    private var next = 0

    var isEmpty: Bool { listeners.isEmpty }

    func add(_ changed: @escaping () -> Void) -> () -> Void {
        let id = next
        next += 1
        listeners[id] = changed
        return { [weak self] in self?.listeners[id] = nil }
    }

    func notify() {
        for id in listeners.keys.sorted() { listeners[id]?() }
    }
}

extension Screen: LoomThemeReader {
    private static let mostColorsAtOnce = 64

    var loomThemeKey: Value { .int(type.palette.identity) }

    var loomBackingScale: Value { .double(scale) }

    func loomColorComponents(_ color: Value) -> Value {
        guard case let .list(colors) = color else { return components(color) }
        return colors.count > Self.mostColorsAtOnce ? .null : .list(colors.map(components))
    }

    func loomObserveTheme(_ changed: @escaping () -> Void) -> () -> Void { themeListeners.add(changed) }

    private func components(_ color: Value) -> Value {
        guard let ink = type.palette.ink(ColorRef(color)) else { return .null }
        return .list([ink.r, ink.g, ink.b, ink.a].map(Value.double))
    }
}
