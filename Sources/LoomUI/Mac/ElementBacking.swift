import LoomCore
import QuartzCore

public final class LoomElementBacking {
    private struct Part {
        weak var element: Element?
        let layer: LoomHostLayer
    }

    private weak var view: LoomView?
    private weak var element: Element?
    private let layer: LoomHostLayer?
    private let parts: [Part]
    private let key = "loom.elementBacking." + UUID().uuidString
    private var isHidden = false

    public init(_ element: Element, in view: LoomView) {
        var parts: [Part] = []
        func collect(_ element: Element) {
            if let layer = element.renderObject as? LoomHostLayer {
                parts.append(Part(element: element, layer: layer))
            } else {
                for child in element.children where element.hostsChosenAlternative(child) && !child.style.hidden { collect(child) }
            }
        }
        collect(element)
        (self.view, self.element, self.parts, layer) = (view, element, parts, element.renderObject as? LoomHostLayer)
    }

    deinit { show() }

    public var isAttached: Bool {
        guard let view, let element, element.renderObject === layer, !parts.isEmpty else { return false }
        return parts.allSatisfy { part in
            guard let content = part.element, content.renderObject === part.layer, content.rendered,
                  sequence(first: content, next: \.parent).contains(where: { $0 === element }) else { return false }
            return sequence(first: part.layer.appKitLayer, next: { $0?.superlayer }).contains { $0 === view.contentLayer }
        }
    }

    public func picture(scale: CGFloat? = nil) -> LoomPixelImage? {
        guard let view, let element else { return nil }
        let frame = view.renderedFrame(element), own = layer?.appKitLayer, bounds = layer?.bounds ?? CGRect(origin: .zero, size: frame.size)
        let scale = scale ?? max(1, view.window?.backingScaleFactor ?? parts.first?.layer.appKitLayer?.contentsScale ?? 1)
        guard LoomElementPicturePlan.fits(bounds.size, scale: scale) else { return nil }
        if let own {
            let flipped = own.contentsAreFlipped() || own.isGeometryFlipped || own.superlayer?.contentsAreFlipped() == true
            return LoomRaster.image(in: bounds, scale: scale, flipped: flipped) { own.render(in: $0) }
        }
        let shown = parts.compactMap { part in part.element.map { (part.layer, view.renderedFrame($0)) } }
        guard shown.count == parts.count else { return nil }
        return LoomRaster.image(in: frame, scale: scale) { context in
            for (layer, child) in shown {
                context.saveGState()
                context.translateBy(x: child.minX - layer.bounds.minX, y: child.minY - layer.bounds.minY)
                layer.appKitLayer?.render(in: context)
                context.restoreGState()
            }
        }
    }

    public func hide() {
        guard !isHidden else { return }
        LoomLayerConceal.hide(parts.compactMap(\.layer.appKitLayer), key: key)
        isHidden = true
    }

    public func show() {
        guard isHidden else { return }
        LoomLayerConceal.show(parts.compactMap(\.layer.appKitLayer), key: key)
        isHidden = false
    }
}
