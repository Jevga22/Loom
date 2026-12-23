import Foundation
import LoomGeometry

public enum LoomHostedLayersPlan {
    public static func shouldReusePlaybackKey(previousIdentity: String?, nextIdentity: String?) -> Bool {
        guard let previousIdentity, let nextIdentity else { return false }
        return previousIdentity == nextIdentity
    }

    public static func shouldApplySampling(_ sampling: String?) -> Bool {
        guard let sampling else { return false }
        return !sampling.isEmpty
    }
}
