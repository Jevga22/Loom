import Foundation
import LoomApp; import LoomCore

@_exported import class LoomApp.LoomImageRequest
@_exported import struct LoomApp.LoomImageOptions
@_exported import protocol LoomApp.LoomImageSource
@_exported import protocol LoomApp.LoomInlineMedia
@_exported import class LoomApp.LoomPickedImages

#if LOOM_PORTABLE
extension LoomInlineMedia {
    var inlineLayer: SimpleLayer? {
        ((self as? LoomHostedLayer)?.mountLayer ?? (self as? LoomNativeContentProvider)?.nativeContent)?.appKitLayer
    }
    func enter(_ host: LoomHost?) {
        if let layer = self as? LoomHostedLayer { layer.mount(in: host) }
        else { (self as? LoomNativeContentProvider)?.attached(to: host) }
    }
}
#endif

public protocol LoomModelAssetSource: AnyObject {
    var modelAssetScope: String { get }
    func modelPayloadData(named name: String) -> Data?
}
