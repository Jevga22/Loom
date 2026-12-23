import Foundation
import LoomGeometry

public enum LoomTooltipSyncPlan {
    public static let debounceInterval: Double = 0.15
    public static let waitEpsilon: Double = 0.005

    public static func shouldReschedule(wait: Double) -> Bool {
        wait > waitEpsilon
    }

    public static func shouldSync(includingProjection: Bool, hasRenderLayerHost: Bool, syncScheduled: Bool) -> Bool {
        includingProjection || (!hasRenderLayerHost && !syncScheduled)
    }

    public static func shouldClearTags(realizedTooltipCount: Int, hasExistingTags: Bool) -> Bool {
        realizedTooltipCount <= 0 && hasExistingTags
    }

    public static func isVisibleOnScreen(isNull: Bool, width: CGFloat, height: CGFloat) -> Bool {
        !isNull && width > 0 && height > 0
    }

    public static func hasChanges(prefix: Int, foundCount: Int, existingCount: Int) -> Bool {
        prefix != foundCount || prefix != existingCount
    }
}
