import Foundation
import LoomCore

extension DocumentWindowInput {
    init?(button: UInt32, modifiers: UInt32) {
        #if os(macOS)
        let control = modifiers & 2 != 0
        #else
        let control = false
        #endif
        switch button {
        case 0: self = .primary(control: control)
        case 1: self = .context
        default: return nil
        }
    }

    static func wheel(dx: Double, dy: Double, precise: Bool, momentum: Bool) -> Self {
        .scroll(dx: dx, dy: dy, phase: precise && !momentum ? .changed : .none, precise: precise, momentum: momentum)
    }
}

extension Screen {
    func announce(_ input: DocumentWindowInput, at p: CGPoint) {
        guard parent == nil else { return }
        report(input, at: p, over: CGRect(origin: .zero, size: size).contains(p))
    }

    private func report(_ input: DocumentWindowInput, at p: CGPoint, over: Bool) {
        let under = over ? child(p) : nil
        if runtime.hasHandler(Self.windowInputHandler) { reportWindowInput(input, over: over) }
        for child in nested.values { child.report(input, at: child.local(p), over: child === under) }
    }
}
