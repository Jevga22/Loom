import Foundation
import LoomGeometry

public enum LoomChartTextCacheRuntimePlan {
    public static let previewTintAlpha: CGFloat = 0.4

    public static func shouldRenderLabel(_ text: String) -> Bool {
        !text.isEmpty
    }

    public static func shouldRoundFont(rounded: Bool) -> Bool {
        rounded
    }
}
