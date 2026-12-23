import Foundation
import LoomCore

#if LOOM_PORTABLE
public enum InteractionContentAnchor {}
#endif

extension InteractionContentAnchor {
    static func isValid(_ rect: CGRect) -> Bool {
        !rect.isEmpty && rect.minX.isFinite && rect.minY.isFinite && rect.width.isFinite && rect.height.isFinite
    }
}

extension LoomDocumentModal {
    static func shouldRelayoutContent(before: CGSize, page: CGSize, contentSize: @autoclosure () -> CGSize, resizing: Bool) -> Bool {
        before != page || (resizing && contentSize() != page)
    }

    static func resizeValues(_ extra: [String: Value], size: CGSize) -> [String: Value] {
        extra.merging(["requested": requested(size)]) { $1 }
    }

    static func morphBorder(borderWidth: CGFloat, alpha: CGFloat) -> CGFloat? {
        alpha > 0 && borderWidth > 0 ? borderWidth : nil
    }
}
