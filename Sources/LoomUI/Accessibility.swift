import Foundation
import LoomCore

struct LoomAccessibilityGroupContext: Equatable {
    let voiceOver: Bool, segmentParent: ObjectIdentifier?, focus: UInt64?, slide: Int?, shown: CGFloat
}

extension LoomView: LoomAccessibilityHost {
    func offersTextActions(_ e: Element) -> Bool { textBox(e)?.actions.isEmpty == false && LoomTextActionRules.handler(of: e) != nil }

    func hostBox(_ e: Element) -> TextBox? {
        if rustDeferredLayout, LoomHostText.id(e.style.spans) != nil { e.textLayout = textBox(e) }
        return (e.textLayout as? TextBox).flatMap { $0.key.host == nil ? nil : $0 }
    }

    func secretText(_ e: Element) -> String? { textSystem.secretText(for: e.style.secretText, format: e.style.secretFormat) }
}
