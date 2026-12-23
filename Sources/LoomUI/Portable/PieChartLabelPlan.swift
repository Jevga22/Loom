import Foundation
import LoomGeometry

public enum LoomPieChartLabelPlan {
    public static func alignedOriginX(lineWidth: CGFloat, centered: Bool) -> CGFloat {
        guard centered else { return 0 }
        return (ceil(lineWidth) - lineWidth) / 2
    }

    public static func baselineY(lineHeight: CGFloat, spacing: CGFloat) -> CGFloat {
        floor(lineHeight - spacing * 2)
    }

    public static func pixelSize(pointSize: CGSize, scale: CGFloat, sideLimit: Int) -> (width: Int, height: Int)? {
        let w = Int(ceil(pointSize.width * scale))
        let h = Int(ceil(pointSize.height * scale))
        guard w > 0, h > 0, w <= sideLimit, h <= sideLimit else { return nil }
        return (w, h)
    }

    public static func shouldRebuildTotal(
        currentText: String?,
        currentLimit: CGFloat?,
        nextText: String,
        nextLimit: CGFloat,
        hasBox: Bool
    ) -> Bool {
        guard hasBox, let currentText, let currentLimit else { return true }
        return currentText != nextText || currentLimit != nextLimit
    }
}
