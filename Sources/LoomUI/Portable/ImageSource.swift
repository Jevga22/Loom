import Foundation
import LoomApp; import LoomCore

@_exported import class LoomApp.LoomImageRequest
@_exported import struct LoomApp.LoomImageOptions

#if LOOM_PORTABLE
public protocol LoomInlineMedia: AnyObject {
    func setPlayable(_ playable: Bool)
}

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

public protocol LoomImageSource: AnyObject {
    func handles(_ name: String) -> Bool
    func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (_ image: LoomPixelImage?, _ animated: Bool) -> Void) -> LoomImageRequest?
    func appliesTransforms(_ name: String) -> Bool
    func loadImage(_ name: String, size: CGSize, scale: CGFloat, options: LoomImageOptions, update: @escaping (_ image: LoomPixelImage?, _ animated: Bool) -> Void) -> LoomImageRequest?
    func inlineMedia(_ id: String, size: CGSize, tint: LoomColor) -> LoomInlineMedia?
    func drawsRowThumbInWindowSpace(_ name: String) -> Bool
    func imageSize(_ name: String, scale: CGFloat) -> CGSize?
    func contentIdentity(_ name: String) -> String
    func thumbnailImage(_ name: String, size: CGSize, scale: CGFloat) -> LoomPixelImage?
    func hasReadyImage(_ name: String, size: CGSize, scale: CGFloat, options: LoomImageOptions) -> Bool
}

public extension LoomImageSource {
    func appliesTransforms(_ name: String) -> Bool { false }
    func inlineMedia(_ id: String, size: CGSize, tint: LoomColor) -> LoomInlineMedia? { nil }
    func drawsRowThumbInWindowSpace(_ name: String) -> Bool { false }
    func contentIdentity(_ name: String) -> String { name }
    func thumbnailImage(_ name: String, size: CGSize, scale: CGFloat) -> LoomPixelImage? { nil }
    func hasReadyImage(_ name: String, size: CGSize, scale: CGFloat, options: LoomImageOptions) -> Bool { false }
    func loadImage(_ name: String, size: CGSize, scale: CGFloat, options: LoomImageOptions, update: @escaping (_ image: LoomPixelImage?, _ animated: Bool) -> Void) -> LoomImageRequest? {
        loadImage(name, size: size, scale: scale, update: update)
    }
    func imageSize(_ name: String, scale: CGFloat) -> CGSize? {
        guard handles(name) else { return nil }
        var delivered: LoomPixelImage?
        if let request = loadImage(name, size: .zero, scale: scale, update: { image, _ in delivered = image }) {
            request.cancel()
            return nil
        }
        return delivered?.pointSize(scale: max(1, scale))
    }
}

public protocol LoomModelAssetSource: AnyObject {
    var modelAssetScope: String { get }
    func modelPayloadData(named name: String) -> Data?
}
