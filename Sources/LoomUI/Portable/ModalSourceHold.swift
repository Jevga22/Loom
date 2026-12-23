import Foundation

protocol ModalHeldSource: AnyObject {
    var isHidden: Bool { get set }
    var heldOpacity: Float? { get set }
    var hostsVisualEffect: Bool { get }
    func holdDidChange(_ isHeld: Bool)
}

final class ModalSourceHold<Source: ModalHeldSource> {
    private enum Restoration {
        case hidden(Bool)
        case opacity(Float?)
    }

    private(set) weak var source: Source?
    private var restoration: Restoration?

    func hold(_ view: Source) {
        source = view
        if view.hostsVisualEffect {
            restoration = .hidden(view.isHidden)
            view.isHidden = true
        } else {
            restoration = .opacity(view.heldOpacity)
            view.heldOpacity = 0
        }
        view.holdDidChange(true)
    }

    func release() {
        guard let view = source, let restoration else { return }
        source = nil
        self.restoration = nil
        switch restoration {
        case let .hidden(hidden): view.isHidden = hidden
        case let .opacity(opacity): if let opacity { view.heldOpacity = opacity }
        }
        view.holdDidChange(false)
    }
}
