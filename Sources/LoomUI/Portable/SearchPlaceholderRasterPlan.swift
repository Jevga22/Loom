import Foundation
import LoomCore

struct LoomSearchPlaceholderRasterPlan {
    let size: CGSize
    let textOrigin: CGPoint

    init(lineWidth: CGFloat, lineHeight: CGFloat, baselineLift: CGFloat) {
        let horizontalPadding: CGFloat = 2
        let spacing = LoomTextBaseline.spacing(lineHeight: lineHeight)
        size = CGSize(width: ceil(lineWidth) + 2 * horizontalPadding, height: ceil(lineHeight))
        textOrigin = CGPoint(x: horizontalPadding, y: floor(lineHeight - spacing * 2) + baselineLift)
    }

    func pixelSize(scale: CGFloat) -> (width: Int, height: Int)? {
        guard let width = Int(exactly: (size.width * scale).rounded()),
              let height = Int(exactly: (size.height * scale).rounded()),
              LoomBitmapPlan(width: width, height: height) != nil else { return nil }
        return (width, height)
    }
}
