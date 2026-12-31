#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomApp; import LoomCore
import LoomNavigation

extension LoomDustWord: @retroactive Equatable {
    public var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    public var seed: Int { Int(truncatingIfNeeded: stream) }
    public static func == (a: Self, b: Self) -> Bool {
        a.stream == b.stream && a.from == b.from && a.until == b.until && a.births == b.births && a.rect == b.rect
    }
}

public final class LoomDustLayer: SimpleLayer {
    @_spi(LoomDesktop) public typealias Word = LoomDustWord

    @_spi(LoomDesktop) public static var drawsSpecks: ((LoomDustLayer, Double, (CGRect, Double) -> Void) -> Void)?
    private static let pictures = 30.0
    @_spi(LoomDesktop) public private(set) var words: [Word] = []
    private var state = LoomDustUpdate()
    private var clock = LoomDustClock()
    private var asksFreeze = false
    private var still: (step: Int, words: [Word], size: CGSize, scale: CGFloat, image: LoomPixelImage?)?

    @_spi(LoomDesktop) public var isFrozen: Bool { clock.frozen }

    @_spi(LoomDesktop) public func time() -> Double {
        let now = LoomHostMotion.now(), frozen = asksFreeze || LoomPortableInput.shared.reducesMotion
        if !clock.frozen { clock.local = now - clock.offset } else if !frozen { clock.offset = now - clock.local }
        clock.frozen = frozen
        return clock.local
    }

    func freeze(_ frozen: Bool) {
        guard asksFreeze != frozen else { return }
        asksFreeze = frozen
        _ = time()
        changed()
    }

    func update(_ rects: [CGRect], birthRate: Double) {
        _ = time()
        let boxes = rects.map(LoomControlRect.init)
        var buffer = [Word](repeating: Word(), count: words.count + boxes.count)
        let count = buffer.count
        state = loom_dust_words(state, words, words.count, boxes, boxes.count, birthRate, clock, &buffer, count)
        guard state.changed else { return }
        buffer.removeLast(count - state.count)
        words = buffer
        changed()
    }

    public override var picture: LoomPixelImage? {
        guard !words.isEmpty, let draws = Self.drawsSpecks, let pixels = LoomRuntimeLimits.bitmap(width: bounds.width, height: bounds.height, scale: contentsScale) else { return nil }
        let now = time(), step = Int((now * Self.pictures).rounded(.down))
        if let still, still.step == step, still.words == words, still.size == bounds.size, still.scale == contentsScale { return still.image }
        var drawing = LoomPictureDrawing(size: CGSize(width: pixels.width, height: pixels.height))
        draws(self, now) { [contentsScale] speck, alpha in
            drawing.fill(CGRect(x: speck.minX * contentsScale, y: CGFloat(pixels.height) - speck.maxY * contentsScale, width: speck.width * contentsScale, height: speck.height * contentsScale),
                         LoomColor(red: 1, green: 1, blue: 1, alpha: CGFloat(alpha)))
        }
        let image = drawing.image()
        still = (step: step, words: words, size: bounds.size, scale: contentsScale, image: image)
        return image
    }
}

public enum SpoilerDust {
    public static func make() -> LoomDustLayer {
        let layer = LoomDustLayer()
        layer.anchorPoint = .zero
        layer.masksToBounds = true
        return layer
    }

    public static func update(_ layer: LoomDustLayer, rect: CGRect, color: LoomColor) {
        let planned = SpoilerDustPlan.wordUpdate(for: rect)
        update(layer, rect: rect, color: color, wordRects: [planned.wordRect], birthRate: planned.birthRate)
    }

    public static func update(_ layer: LoomDustLayer, rect: CGRect, color: LoomColor, wordRects: [CGRect], birthRate: Float) {
        if layer.frame != rect { layer.frame = rect }
        if layer.contentsTint != color { layer.contentsTint = color }
        layer.update(wordRects, birthRate: Double(birthRate))
    }

    public static func freeze(_ layer: SimpleLayer, _ frozen: Bool) { (layer as? LoomDustLayer)?.freeze(frozen) }
}
#endif
