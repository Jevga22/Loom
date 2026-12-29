import CLoomBridge
import Foundation

public struct LoomWallpaperPatternArgs: Equatable {
    public var size: CGSize?
    public var tiled: Bool
    public var blend: Bool
    public var opacity: Float
    public var fromBottom: Bool

    public init(size: CGSize? = nil, tiled: Bool, blend: Bool, opacity: Float, fromBottom: Bool) {
        (self.size, self.tiled, self.blend, self.opacity, self.fromBottom) = (size, tiled, blend, opacity, fromBottom)
    }

    package init(_ record: LoomRecord, size: CGSize? = nil, colorCount: Int, intensityValue: CGFloat, isDark: Bool) {
        if case let .list(wh)? = record["patternSize"], wh.count == 2 {
            self.size = CGSize(width: wh[0].asCoordinate ?? 0, height: wh[1].asCoordinate ?? 0)
        } else {
            self.size = size
        }
        let invert = record["invert"] ?? .null
        let pattern = loom_wallpaper_pattern(colorCount, invert == .null ? isDark : invert.isTruthy, intensityValue)
        (tiled, blend, opacity, fromBottom) = (pattern.tiled, pattern.blends, pattern.opacity, pattern.bottom)
    }
}

public final class LoomWallpaperPattern {
    public private(set) var name = ""
    public private(set) var image: LoomPixelImage?
    public var args: LoomWallpaperPatternArgs?
    private var asked = CGSize.zero
    private var cancel: (() -> Void)?
    private var generation = 0

    public init() {}

    deinit { cancel?() }

    public func load(_ next: String, pixels: CGSize, start: (_ done: @escaping (LoomPixelImage?) -> Void) -> (() -> Void)?, arrived: @escaping () -> Void) -> LoomPixelImage? {
        if next == name {
            guard pixels.width > asked.width || pixels.height > asked.height else { return image }
            cancel?()
            cancel = nil
            generation += 1
        } else {
            drop()
            name = next
        }
        asked = pixels
        let current = generation
        var sharpens = image != nil
        var synchronous = true
        let started = start { [weak self] image in
            guard let self, self.generation == current, image != nil || !sharpens else { return }
            sharpens = false
            self.image = image
            if !synchronous { arrived() }
        }
        synchronous = false
        if generation == current { cancel = started } else { started?() }
        return image
    }

    public func drop() {
        guard !name.isEmpty || cancel != nil else { return }
        cancel?()
        cancel = nil
        name = ""
        image = nil
        args = nil
        generation += 1
    }
}
