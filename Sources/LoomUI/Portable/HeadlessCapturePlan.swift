import Foundation
import LoomGeometry

enum LoomHeadlessCapturePlan {
    static let defaultScale: CGFloat = 2
    static let defaultFrame = CGRect(x: 0, y: 0, width: 1080, height: 800)
    static let defaultBenchRate = 60
    static let headlessEnvKey = "LOOM_HEADLESS"

    static func isHeadlessEnabled(_ value: String?) -> Bool {
        value == "1"
    }

    struct PixelSize: Equatable {
        let width: Int
        let height: Int
    }

    static func pixelSize(for size: CGSize, scale: CGFloat) -> PixelSize {
        PixelSize(width: Int((size.width * scale).rounded()), height: Int((size.height * scale).rounded()))
    }

    static func compositionFrame(windowSize: CGSize, boundsSize: CGSize) -> CGRect {
        CGRect(x: 0, y: 0, width: windowSize.width, height: max(windowSize.height, boundsSize.height))
    }
}
