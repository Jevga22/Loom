import Foundation
import LoomCore

struct PointerLook: Equatable {
    var bar: ObjectIdentifier?
    var colored: ObjectIdentifier?
    var content: ObjectIdentifier?
    var tilt: CGPoint?
    var tooltip: CGPoint?
    var tooltipText: String?

    init(_ painter: Painter, at point: CGPoint?, tooltip: (text: String, at: CGPoint)?) {
        bar = painter.bar.shown.map(ObjectIdentifier.init)
        colored = painter.hoverColored.map(ObjectIdentifier.init)
        content = painter.hoverContent.map(ObjectIdentifier.init)
        tilt = painter.document.uses(.pointerTransform) ? point : nil
        self.tooltip = tooltip?.at
        tooltipText = tooltip?.text
    }
}
