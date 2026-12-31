import Foundation
import LoomCore
import LoomCoreAnimationCA

extension Element {
    public var shownShaderFrames: Int { (renderObject as? LoomLayer)?.shader?.shown ?? 0 }
}

extension LoomLayerHost {
    public func shownShaderFrames(id: String) -> Int { element(id: id)?.shownShaderFrames ?? 0 }
}
