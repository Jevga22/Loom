import AppKit
import LoomCore

public enum LoomAssets {
    public static func data(_ name: String) -> Data? { NSDataAsset(name: name)?.data }
}

public struct LoomImage: Hashable {
    private let native: NSImage

    public init(_ image: CGImage) { self.init(image, size: image.systemSize) }
    public init(_ image: CGImage, size: CGSize) { native = NSImage(cgImage: image, size: size) }
    public init(size: CGSize) { native = NSImage(size: size) }

    public init?(data: Data) {
        guard let image = NSImage(data: data) else { return nil }
        native = image
    }

    public init?(named name: String, in bundle: Bundle? = nil) {
        guard let image = bundle.map({ $0.image(forResource: name) }) ?? NSImage(named: name) else { return nil }
        native = image
    }

    @available(macOS 11.0, *)
    public init?(symbol name: String, size: CGFloat, weight: LoomFontWeight) {
        guard let image = NSImage(systemSymbolName: name, accessibilityDescription: nil)?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: size, weight: weight.native)) else { return nil }
        native = image
    }

    public init?(vector: LoomVector, scaling: LoomVectorTable.Scaling = .vector, raster: LoomIconRaster = .shared) {
        guard let image = LoomIconImage.make(vector, scaling: scaling, raster: raster) else { return nil }
        native = image
    }

    public var size: CGSize { native.size }
    public var cgImage: CGImage? { native.cgImage(forProposedRect: nil, context: nil, hints: nil) }
    public func cgImage(scale: CGFloat, size: CGSize? = nil) -> CGImage? {
        var rect = CGRect(origin: .zero, size: size ?? native.size)
        return native.cgImage(forProposedRect: &rect, context: nil, hints: [.ctm: AffineTransform(scale: scale)])
    }

    public var identity: AnyObject { native }
    public var pattern: CGColor { NSColor(patternImage: native).cgColor }

    public static func == (lhs: Self, rhs: Self) -> Bool { lhs.native === rhs.native }
    public func hash(into hasher: inout Hasher) { hasher.combine(ObjectIdentifier(native)) }

    public func precomposed(_ color: CGColor? = nil, flipVertical: Bool = false, flipHorizontal: Bool = false, scale: CGFloat = System.backingScale, zoom: CGFloat = 1) -> CGImage {
        native.precomposed(color, flipVertical: flipVertical, flipHorizontal: flipHorizontal, scale: scale, zoom: zoom)
    }
}

public extension LoomImage {
    struct Weak {
        private weak var native: NSImage?
        public init(_ image: LoomImage) { native = image.native }
        public var image: LoomImage? { native.map { LoomImage($0) } }
    }

    init(_ image: NSImage) { native = image }
    var nsImage: NSImage { native }
}

public final class LoomImageLoad {
    private let display = ImageLayer()
    private var request: LoomImageRequest?
    private var generation = 0
    public var layer: CALayer { display }
    public var didDisplay: ((CGImage) -> Void)? { didSet { noteDisplay() } }
    public var image: CGImage? {
        get { display.contents as! CGImage? }
        set { display.applyLoaded(newValue, animated: false); noteDisplay() }
    }

    public init() {
        display.anchorPoint = .zero
    }

    public var preventsCapture = false {
        didSet {
            guard oldValue != preventsCapture else { return }
            clear()
            guard preventsCapture, #available(macOS 10.15, *) else { display.mask = nil; return }
            let placeholder = LoomCaptureMask.Placeholder()
            display.mask = placeholder
            LoomCaptureMask.make { [weak display, weak placeholder] mask in
                guard let display, let placeholder, display.mask === placeholder else { return }
                mask.frame = display.bounds
                display.mask = mask
            }
        }
    }

    public func noteDisplay() {
        if let image { didDisplay?(image) }
    }

    public func clear() {
        cancel()
        image = nil
    }

    public func cancel() {
        generation &+= 1
        let previous = request
        request = nil
        previous?.cancel()
    }

    public func load(_ start: (@escaping (CGImage?, Bool) -> Void) -> LoomImageRequest?) {
        let next = generation &+ 1
        cancel()
        guard generation == next else { return }
        let pending = start { [weak self] image, animated in
            guard let self, generation == next else { return }
            display.applyLoaded(image, animated: animated && display.contents != nil)
            noteDisplay()
        }
        if generation == next { request = pending } else { pending?.cancel() }
    }

    static weak var loading: ImageLayer?
    static var offered: CGImage?

    public static var rasterSpace: CGColorSpace? {
        loading?.rasterSpace
    }

    public static var shownImage: CGImage? {
        guard let layer = loading, layer.offersShown, let contents = layer.contents else { return nil }
        let object = contents as AnyObject
        guard CFGetTypeID(object) == CGImage.typeID else { return nil }
        let image = object as! CGImage
        offered = image
        return image
    }
}

public extension LoomImageOptions {
    func cornerPath(in rect: CGRect) -> CGPath { LoomCornerRadii(self).path(rect) }
}

public protocol LoomInlineMedia: AnyObject {
    var layer: CALayer { get }
    func setPlayable(_ playable: Bool)
    func hosted(in view: NSView?)
}

public extension LoomInlineMedia {
    func hosted(in view: NSView?) {}
}

extension LoomCornerRadii {
    init(_ options: LoomImageOptions) {
        self.init()
        topLeading = options.topLeft
        topTrailing = options.topRight
        bottomLeading = options.bottomLeft
        bottomTrailing = options.bottomRight
    }
}
