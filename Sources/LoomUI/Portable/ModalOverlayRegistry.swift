protocol ModalOverlayHost: AnyObject {
    associatedtype Window: AnyObject
    var window: Window { get }
    var mainWindow: Window? { get }
    var sourceWindow: Window? { get }
    var hostedPresentation: AnyObject? { get }
}

final class ModalOverlayRegistry<Overlay: ModalOverlayHost> {
    typealias Window = Overlay.Window

    private struct Weak {
        weak var presentation: Overlay?
    }

    private var active: [Weak] = []

    private func liveOverlays() -> [Overlay] {
        active.removeAll { $0.presentation == nil }
        return active.compactMap(\.presentation)
    }

    private func register(_ presentation: Overlay) -> Overlay {
        active.append(Weak(presentation: presentation))
        return presentation
    }

    func resolve(
        for requested: Window,
        keyWindow: () -> Window?,
        parent: (Window) -> Window?,
        isVisible: (Window) -> Bool,
        create: (Window, Window) -> Overlay
    ) -> Overlay? {
        let live = liveOverlays()
        if let existing = live.first(where: { $0.window === requested }) { return existing }
        let source: Window?
        let main: Window
        if let owner = parent(requested) {
            source = requested
            main = owner
        } else {
            main = requested
            source = keyWindow().flatMap { parent($0) === requested ? $0 : nil }
        }
        if let existing = live.first(where: { $0.mainWindow === main }), source == nil || existing.sourceWindow === source {
            return existing
        }
        guard let source, isVisible(source) else { return nil }
        if let existing = live.first(where: { $0.mainWindow === main && $0.sourceWindow === source }) { return existing }
        return register(create(main, source))
    }

    func adopt(window: Window, host: AnyObject, create: () -> Overlay) -> Overlay {
        if let existing = liveOverlays().first(where: { $0.hostedPresentation === host && $0.window === window }) {
            return existing
        }
        return register(create())
    }
}
