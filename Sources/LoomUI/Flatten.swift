import Foundation
import LoomCore
import LoomCoreAnimationCA
import LoomGeometry

typealias DrawOp = FlatOp<LoomTheme>
typealias FlatPlan = FlatDrawing<LoomTheme>

extension TextBox: FlatText {}

extension LoomTheme: FlatTheme {
    package func image(for e: Element, size: CGSize, scale: CGFloat) -> CGImage? {
        ImageLayer.image(for: e, size: size, theme: self, scale: scale)
    }

    package static func faded(_ color: CGColor, by opacity: CGFloat) -> CGColor {
        color.copy(alpha: color.alpha * opacity) ?? color
    }

    package static func drawnCorners(_ s: ElementStyle) -> LoomCornerRadii? {
        guard let radii = LoomCornerRadii(s.corners, fallback: s.cornerRadius), radii.drawn else { return nil }
        return radii
    }

    package static func text(_ e: Element, refreshedBy system: TextSystem?) -> TextBox? {
        if e.textStamp != e.styleStamp { system?.refreshPaintOnly(e) }
        return e.textLayout as? TextBox
    }

    package static func prepared(_ vector: LoomVector) -> VectorPrepared {
        LoomVectorRender.prepared(vector)
    }
}

final class FlatLayer: LoomLayer {
    override var canHaveNativeDescendants: Bool { false }
    var generation = 0
    var bareTextCell = false
    var nativeBackground = false

    private(set) var displayedGeneration: Int?
    weak var renderer: LoomEffectHost?

    override var contents: Any? {
        get { super.contents }
        set {
            super.contents = newValue
            displayedGeneration = newValue == nil ? nil : generation
            (renderer?.hostView as? LoomView)?.invalidateRenderedText()
        }
    }

    private(set) var overlays: [FlatLayer?] = []

    override func commonInit() {
        super.commonInit()
        contentsGravity = .bottomLeft
    }
}

extension Flattener {
    static func isFlattenable(_ e: Element) -> Bool {
        hasFlatStyles(e, scope: .row, drawsItself: drawsItself)
    }

    static func isDrawnTextBox(_ e: Element) -> Bool {
        let s = e.style
        guard isTextBox(e), s.pressColor == nil, !e.defaultHoverFeedback, let radii = LoomCornerRadii(s.corners, fallback: s.cornerRadius), radii.drawn, radii.uniform != nil else { return false }
        return hasFlatStyles(e, scope: .drawnRoot, drawsItself: drawsItself)
    }

    private static func drawsItself(_ e: Element) -> Bool {
        guard e.kind == .text else {
            let s = e.style
            return LoomImageNames.isWatched(LoomSymbolStyle.fallback(e, name: s.image) ?? s.image) || LoomImagePlacement.viewportRect(s.contentMode) != nil
        }
        if e.hasExtendedStyle {
            let s = e.style
            if TextSystem.hasSpoilers(s) || TextSystem.hasEmoji(s) { return true }
        }
        guard let box = e.textLayout as? TextBox else { return false }
        return box.rastersOnMain || !box.spoilers.isEmpty || !box.emojis.isEmpty
    }
}

struct FlatImageKey: Hashable {
    static let cache = LoomImageCache<FlatImageKey>(byteLimit: 4 << 20, countLimit: 256)

    private var numbers: [CGFloat] = []
    private var colors: [CGColor] = []
    private var texts: [TextKey] = []
    private var radii: [LoomCornerRadii] = []
    private var images: [CGImage] = []
    private var modes: [String] = []
    private var palettes: [Int] = []
    private var space: CGColorSpace

    init?(_ ops: [DrawOp], size: CGSize, scale: CGFloat, space: CGColorSpace) {
        self.space = space
        numbers = [size.width, size.height, scale]
        for op in ops {
            switch op {
            case let .drawnFill(r, c, rr):
                numbers += [0, r.minX, r.minY, r.width, r.height]
                colors.append(c)
                radii.append(rr)
            case let .text(r, box, c, inset, align):
                if box.key.secret { return nil }
                numbers += [1, r.minX, r.minY, r.width, r.height, box.width, inset.top, inset.leading, inset.bottom, inset.trailing, CGFloat(align.rawValue)]
                colors.append(c)
                texts.append(box.key)
                if box.themed { palettes.append(box.paletteIdentity) }
            case let .image(r, img, mode, imgScale, alpha, radius):
                numbers += [2, r.minX, r.minY, r.width, r.height, imgScale, alpha, radius]
                images.append(img)
                modes.append(mode)
            case let .fill(r, c, radius, ellipse):
                numbers += [ellipse ? 4 : 3, r.minX, r.minY, r.width, r.height, radius]
                colors.append(c)
            default:
                return nil
            }
        }
    }
}

final class FlatRasterizer {
    static let shared = FlatRasterizer()
    private let queue = DispatchQueue(label: "loom.flat", qos: .userInitiated, attributes: .concurrent)
    private lazy var afterFrame = LoomAfterFrameWork(queue: queue)

    func waitForPending() {
        afterFrame.start()
        queue.sync(flags: .barrier) {}
    }
}
