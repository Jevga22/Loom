import Foundation
import LoomCore

final class ZeroTextMeasurer: TextMeasurer {
    func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize { .zero }
    func imageSize(_ element: Element) -> CGSize { .zero }
}

final class FixedTextMeasurer: TextMeasurer {
    func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize { CGSize(width: 40, height: 10) }
    func imageSize(_ element: Element) -> CGSize { .zero }
}
