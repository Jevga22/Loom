import Foundation
import LoomCore

public protocol LoomInlineMedia: AnyObject {
    func setPlayable(_ playable: Bool)
}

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

public final class LoomPickedImages: LoomImageSource {
    public static let prefix = "picked:"
    private static var serial = 0

    public let limit: Int
    private let fallback: LoomImageSource?
    private var images: [(name: String, image: LoomPixelImage)] = []

    public init(limit: Int = 2, fallback: LoomImageSource? = nil) {
        self.limit = max(1, limit)
        self.fallback = fallback
    }

    public var count: Int { images.count }

    public func add(_ image: LoomPixelImage) -> String {
        LoomPickedImages.serial += 1
        let name = LoomPickedImages.prefix + String(LoomPickedImages.serial)
        images.append((name, image))
        if images.count > limit { images.removeFirst(images.count - limit) }
        return name
    }

    public func image(_ name: String) -> LoomPixelImage? { images.first { $0.name == name }?.image }
    public func remove(_ name: String) { images.removeAll { $0.name == name } }
    public func removeAll() { images.removeAll() }

    private func owns(_ name: String) -> Bool { name.hasPrefix(Self.prefix) }
    public func handles(_ name: String) -> Bool { owns(name) || fallback?.handles(name) == true }
    public func appliesTransforms(_ name: String) -> Bool { !owns(name) && fallback?.appliesTransforms(name) == true }
    public func drawsRowThumbInWindowSpace(_ name: String) -> Bool { !owns(name) && fallback?.drawsRowThumbInWindowSpace(name) == true }
    public func contentIdentity(_ name: String) -> String { owns(name) ? name : fallback?.contentIdentity(name) ?? name }
    public func inlineMedia(_ id: String, size: CGSize, tint: LoomColor) -> LoomInlineMedia? { fallback?.inlineMedia(id, size: size, tint: tint) }

    public func thumbnailImage(_ name: String, size: CGSize, scale: CGFloat) -> LoomPixelImage? {
        owns(name) ? nil : fallback?.thumbnailImage(name, size: size, scale: scale)
    }

    public func hasReadyImage(_ name: String, size: CGSize, scale: CGFloat, options: LoomImageOptions) -> Bool {
        owns(name) ? image(name) != nil : fallback?.hasReadyImage(name, size: size, scale: scale, options: options) == true
    }

    public func imageSize(_ name: String, scale: CGFloat) -> CGSize? {
        owns(name) ? image(name)?.pointSize(scale: max(1, scale)) : fallback?.imageSize(name, scale: scale)
    }

    public func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (LoomPixelImage?, Bool) -> Void) -> LoomImageRequest? {
        guard owns(name) else { return fallback?.loadImage(name, size: size, scale: scale, update: update) }
        update(image(name), false)
        return nil
    }

    public func loadImage(_ name: String, size: CGSize, scale: CGFloat, options: LoomImageOptions, update: @escaping (LoomPixelImage?, Bool) -> Void) -> LoomImageRequest? {
        if owns(name) { update(image(name), false); return nil }
        guard let fallback else { return nil }
        return fallback.appliesTransforms(name) ? fallback.loadImage(name, size: size, scale: scale, options: options, update: update) : fallback.loadImage(name, size: size, scale: scale, update: update)
    }
}
