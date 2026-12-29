import LoomCore

public final class LoomLetters {
    public let frames: [CGRect]
    public var count: Int { frames.count }
    public var isActive: Bool { !ended }

    let container: LetterLayer
    let layers: [LetterLayer]
    weak var host: TextLayer?
    fileprivate weak var ink: CALayer?
    var ended = false

    private let box: UInt64
    private let color: CGColor
    private let size: CGSize
    private let scale: CGFloat
    private let inset: Insets
    private let align: Align

    #if DEBUG
    static var live = 0
    #endif

    public func end() {
        if let h = host, h.letters === self {
            h.endLetters()
        } else {
            finish()
        }
    }

    func finish() {
        guard !ended else { return }
        ended = true
        host = nil
        container.removeFromSuperlayer()
        ink?.isHidden = false
        ink?.setValue(nil, forKey: "loomLetters")
    }

    func matches(_ box: TextBox, _ color: CGColor, _ size: CGSize, _ scale: CGFloat, _ inset: Insets, _ align: Align) -> Bool {
        self.box == box.serial && size == self.size && scale == self.scale && inset == self.inset && align == self.align && CFEqual(color, self.color)
    }

    deinit {
        #if DEBUG
        LoomLetters.live -= 1
        #endif
    }

    static var maxLetters: Int { LoomTextPathLayout.maxPhysicsLetters }

    init?(box: TextBox, color: CGColor, bounds: CGRect, scale rawScale: CGFloat, inset: Insets, align: Align, space: CGColorSpace) {
        let hosted = box.key.host != nil
        let scale = max(1, rawScale)
        guard let atlas = LoomGlyphAtlas.make(box: box, color: color, bounds: bounds, scale: rawScale, inset: inset, align: align, space: space, limit: LoomLetters.maxLetters) else { return nil }
        let container = LetterLayer()
        container.frame = bounds
        container.contentsScale = scale
        func addFills(_ fills: [(rect: CGRect, color: CGColor)]) {
            for fill in fills {
                let layer = LetterLayer()
                layer.contentsScale = scale
                layer.frame = fill.rect.offsetBy(dx: atlas.at.x, dy: atlas.at.y)
                layer.backgroundColor = fill.color
                container.addSublayer(layer)
            }
        }
        if hosted { addFills(box.backgroundFills) }
        frames = atlas.glyphs.map(\.frame)
        layers = atlas.glyphs.map { glyph in
            let layer = LetterLayer()
            layer.contents = atlas.image
            layer.contentsScale = scale
            layer.contentsRect = glyph.cell
            layer.frame = glyph.frame
            container.addSublayer(layer)
            return layer
        }
        if hosted { addFills(box.fills) }
        self.container = container
        self.box = box.serial
        self.color = color
        self.size = bounds.size
        self.scale = rawScale
        self.inset = inset
        self.align = align
        #if DEBUG
        LoomLetters.live += 1
        #endif
    }
}

extension LoomView {
    private func letterInk(_ element: Element) -> CALayer? {
        guard element.kind == .text, let page = rustPage else { return nil }
        return page.layers(of: [element])[ObjectIdentifier(element)]?.last
    }

    public func beginLetters(_ element: Element) -> LoomLetters? {
        if let t = element.renderObject as? TextLayer { return t.beginLetters() }
        guard let ink = letterInk(element), let parent = ink.superlayer else { return nil }
        if let letters = ink.value(forKey: "loomLetters") as? LoomLetters { return letters }
        guard !ink.isHidden, let box = rustPage?.drawnText(element.style.id) ?? textBox(element),
              let letters = LoomLetters(box: box, color: theme.color(element.effectiveForeground, default: "text"),
                                        bounds: ink.bounds, scale: themeScale, inset: Insets(), align: element.style.textAlign,
                                        space: pipeline.renderer.space) else { return nil }
        LoomLayerTransaction.begin(animated: false)
        letters.container.frame = ink.frame
        parent.insertSublayer(letters.container, above: ink)
        ink.isHidden = true
        ink.setValue(letters, forKey: "loomLetters")
        letters.ink = ink
        LoomLayerTransaction.commit()
        return letters
    }

    public func activeLetters(_ element: Element) -> LoomLetters? {
        (element.renderObject as? TextLayer)?.letters ?? letterInk(element)?.value(forKey: "loomLetters") as? LoomLetters
    }
}
