import Foundation
import LoomCore
import LoomGeometry

package protocol FlatText {
    var size: CGSize { get }
}

package protocol FlatTheme {
    associatedtype Text: FlatText
    associatedtype Shaper
    associatedtype Corners
    associatedtype Prepared

    func color(_ ref: ColorRef?, default token: String) -> LoomColor
    func colorOrNil(_ ref: ColorRef?) -> LoomColor?
    func resolvedImageScale(fallback: CGFloat) -> CGFloat
    func image(for e: Element, size: CGSize, scale: CGFloat) -> LoomPixelImage?
    static func faded(_ color: LoomColor, by opacity: CGFloat) -> LoomColor
    static func drawnCorners(_ s: ElementStyle) -> Corners?
    static func text(_ e: Element, refreshedBy shaper: Shaper?) -> Text?
    static func prepared(_ vector: LoomVector) -> Prepared
}

package enum FlatOp<Theme: FlatTheme> {
    case fill(CGRect, LoomColor, CGFloat, ellipse: Bool)
    case drawnFill(CGRect, LoomColor, Theme.Corners)
    case stroke(CGRect, LoomColor, CGFloat, CGFloat)
    case text(CGRect, Theme.Text, LoomColor, Insets, Align)
    case image(CGRect, LoomPixelImage, String, scale: CGFloat, opacity: CGFloat, radius: CGFloat)
    case vector(CGRect, LoomVector, Theme.Prepared, LoomColor, LoomColor?)
    case translucent(CGRect, CGFloat, [FlatOp])

    var rect: CGRect {
        switch self {
        case let .fill(r, _, _, _), let .drawnFill(r, _, _), let .stroke(r, _, _, _), let .text(r, _, _, _, _), let .image(r, _, _, _, _, _), let .vector(r, _, _, _, _), let .translucent(r, _, _): return r
        }
    }

    static func usedWidth(_ ops: [FlatOp], size: CGSize) -> CGFloat {
        let maxX = ops.reduce(CGFloat.zero) { edge, op in
            switch op {
            case let .text(r, box, _, inset, .start): return max(edge, r.minX + inset.leading + box.size.width + 2)
            case let .translucent(_, _, content): return max(edge, usedWidth(content, size: size))
            default: return max(edge, op.rect.maxX)
            }
        }
        return min(size.width, ceil(maxX))
    }
}

package struct FlatDrawing<Theme: FlatTheme> {
    package typealias Op = FlatOp<Theme>

    package private(set) var ops: [Op] = []
    private(set) var overlays: [[Op]] = []
    private var levels = FlatLevels()

    package init() {}

    mutating func lift(_ r: CGRect) {
        levels.lift(r)
    }

    mutating func append(_ op: Op) {
        let level = levels.level(of: op.rect)
        guard level > 0 else { return ops.append(op) }
        while overlays.count < level { overlays.append([]) }
        overlays[level - 1].append(op)
    }

    package mutating func paint(_ e: Element, _ s: ElementStyle, in r: CGRect, alpha: CGFloat, roundsImage: Bool, theme: Theme, grid: LoomInterfaceScale, shaper: Theme.Shaper?, surface: (color: LoomColor, radius: CGFloat)? = nil) {
        if e.kind == .searchField, s.stripWheel { return }
        func color(_ c: LoomColor) -> LoomColor { alpha < 1 ? Theme.faded(c, by: alpha) : c }
        switch e.kind {
        case .circle, .rect:
            if let c = theme.colorOrNil(s.background ?? s.foreground) {
                let circle = e.kind == .circle
                append(.fill(r, color(c), circle ? min(r.width, r.height) / 2 : s.cornerRadius, ellipse: circle && r.width == r.height))
            }
        case .divider:
            let slot = r.inset(by: s.padding)
            let ink = grid.divider(slot, slot: slot.size, vertical: e.isInRow)
            append(.fill(ink, color(theme.color(s.foreground ?? s.background, default: "separator")), 0, ellipse: false))
        default:
            if let c = surface?.color ?? theme.colorOrNil(s.background) {
                if let corners = Theme.drawnCorners(s) {
                    append(.drawnFill(r, color(c), corners))
                } else {
                    append(.fill(r, color(c), surface?.radius ?? s.cornerRadius, ellipse: false))
                }
            }
        }
        if s.borderWidth > 0 {
            let radius = e.kind == .circle ? min(r.width, r.height) / 2 : (surface?.radius ?? s.cornerRadius)
            append(.stroke(r, color(theme.color(s.borderColor, default: "separator")), grid.stroke(s.borderWidth), radius))
        }
        switch e.kind {
        case .text:
            if let box = Theme.text(e, refreshedBy: shaper) { append(.text(r, box, color(theme.color(e.effectiveForeground, default: "text")), s.padding, s.textAlign)) }
        case .image:
            if !r.isEmpty, !s.image.isEmpty, let img = theme.image(for: e, size: r.size, scale: grid.density) {
                let radius = s.clip && roundsImage ? min(s.cornerRadius, min(r.width, r.height) / 2) : 0
                append(.image(r, img, s.contentMode, scale: theme.resolvedImageScale(fallback: grid.density), opacity: alpha, radius: radius))
            }
        case .svg:
            if let v = s.vector { append(.vector(r.inset(by: s.padding), v, Theme.prepared(v), theme.color(e.effectiveForeground, default: "text"), theme.colorOrNil(s.tint))) }
        default:
            break
        }
    }
}
