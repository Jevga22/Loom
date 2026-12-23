import Foundation
import LoomCore

extension TextSystem {
    private static let knownFieldMetrics = FieldMetricsCache()

    static func fieldMetrics(_ font: LoomFont) -> (height: CGFloat, baseline: CGFloat)? {
        knownFieldMetrics.metrics(name: font.fontName, size: font.pointSize) {
            Thread.isMainThread ? LoomCoreTextBackend.singleLineFieldMetrics(font) : nil
        }
    }
}
