import Foundation
import LoomGeometry

public enum LoomImageLoadPlan {
    public static func shouldAnimateLoad(animated: Bool, hasExistingContents: Bool) -> Bool {
        animated && hasExistingContents
    }

    public static func shouldDeliverLoad(currentGeneration: Int, expectedGeneration: Int) -> Bool {
        currentGeneration == expectedGeneration
    }

    public static func shouldResetCaptureMask(oldValue: Bool, newValue: Bool) -> Bool {
        oldValue != newValue
    }
}
