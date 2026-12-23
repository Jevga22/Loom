import LoomCore
@_exported import enum LoomCore.LoomWallpaperGradient

extension LoomWallpaperLayer {
    func sourcePattern(_ name: String, source: LoomImageSource, size: CGSize, scale: CGFloat) -> CGImage? {
        if name == patternName { return patternImage }
        let generation = beginPattern(name)
        var synchronous = true
        let request = source.loadImage(name, size: size, scale: scale) { [weak self] image, _ in
            guard let self, self.setPatternImage(image, generation: generation) else { return }
            if !synchronous { self.redrawPattern() }
        }
        synchronous = false
        if let request {
            trackPatternRequest(generation: generation) { request.cancel() }
        }
        return patternImage
    }

    private func redrawPattern() {
        guard let args = patternArgs else { return }
        LoomLayerTransaction.still {
            LoomWallpaperBackground.applyPattern(self, image: patternImage, size: args.size ?? LoomWallpaperBackground.pointSize(patternImage, scale: contentsScale), tiled: args.tiled, blend: args.blend, opacity: args.opacity, fromBottom: args.fromBottom)
        }
    }
}

extension LoomWallpaperGradient {
    public static func preview(size: CGSize, colors: [CGColor], flipVertical: Bool = false) -> CGImage {
        let values = colors.prefix(4).map { color -> [Float] in
            let native = color.native, c = native.colorSpace.colorSpaceModel == .rgb ? native : native.usingColorSpace(.sRGB) ?? .black
            return [c.redComponent, c.greenComponent, c.blueComponent].map { min(1, max(0, Float($0))) }
        }
        return still(size: size, colors: values, phase: 0, flipVertical: flipVertical)
            ?? image(size: CGSize(width: 1, height: 1), colors: values, positions: positions(0))!
    }

    static let sRGB = LoomRasterSpace.sRGB

    static func rgb(_ color: CGColor) -> [Float] {
        let c = color.colorSpace?.name == CGColorSpace.sRGB ? color : (color.converted(to: sRGB, intent: .defaultIntent, options: nil) ?? color)
        let p = c.components ?? [0, 0, 0]
        if p.count >= 3 { return [Float(p[0]), Float(p[1]), Float(p[2])] }
        return [Float(p[0]), Float(p[0]), Float(p[0])]
    }

    private struct Key: Hashable {
        let width: Int
        let height: Int
        let colors: [[Float]]
        let from: Int
        let to: Int
        let duration: Double
        var flipVertical = false
    }

    private static let stillLock = NSLock()
    private static let stills = LoomImageCache<Key>(byteLimit: 16 << 20, countLimit: 16)
    private static var morphs: [Key: [CGImage]] = [:]

    static func purgeImages() {
        stillLock.lock()
        stills.removeAll()
        stillLock.unlock()
        morphs.removeAll()
    }

    static func still(size: CGSize, colors: [[Float]], phase: Int, flipVertical: Bool = false) -> CGImage? {
        guard let (width, height) = LoomRuntimeLimits.bitmap(width: max(1, size.width), height: max(1, size.height), scale: 1, rounding: .towardZero) else { return nil }
        let key = Key(width: width, height: height, colors: colors, from: phase, to: phase, duration: 0, flipVertical: flipVertical)
        stillLock.lock()
        let hit = stills.get(key)
        stillLock.unlock()
        if let hit { return hit }
        guard let made = image(size: size, colors: colors, positions: positions(phase), flipVertical: flipVertical) else { return nil }
        stillLock.lock()
        stills.set(key, made)
        stillLock.unlock()
        return made
    }

    static func morph(size: CGSize, colors: [[Float]], from: Int, to: Int, duration: Double) -> [CGImage] {
        let key = Key(width: Int(size.width), height: Int(size.height), colors: colors, from: from, to: to, duration: duration)
        if let hit = morphs[key] { return hit }
        let made = frames(size: size, colors: colors, from: from, to: to, duration: duration)
        if morphs.count >= 8 { morphs.removeAll() }
        morphs[key] = made
        return made
    }

    static func image(size: CGSize, colors: [[Float]], positions: [CGPoint], flipVertical: Bool = false) -> CGImage? {
        guard let (width, height) = LoomRuntimeLimits.bitmap(width: max(1, size.width), height: max(1, size.height), scale: 1, rounding: .towardZero) else { return nil }
        let rowBytes = LoomBitmap.rowBytes(width)
        let bytes = pixels(width: width, height: height, rowBytes: rowBytes, colors: colors, positions: positions, flipVertical: flipVertical)
        guard let provider = CGDataProvider(data: Data(bytes) as CFData) else { return nil }
        return CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                       bytesPerRow: rowBytes, space: LoomRasterSpace.sRGB, bitmapInfo: CGBitmapInfo(rawValue: LoomBitmap.bgra),
                       provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }

    static func frames(size: CGSize, colors: [[Float]], from: Int, to: Int, duration: Double) -> [CGImage] {
        let start = positions(from), end = positions(to)
        let steps = morphSteps(duration: duration)
        var images: [CGImage] = []
        images.reserveCapacity(steps.count)
        var previousStep: CGFloat?
        for stepT in steps {
            if stepT == previousStep, let previous = images.last {
                images.append(previous)
                continue
            }
            let morphed = morphedPositions(from: start, to: end, step: stepT)
            if let image = image(size: size, colors: colors, positions: morphed) {
                images.append(image)
                previousStep = stepT
            }
        }
        return images
    }

    static func apply(_ layer: LoomWallpaperLayer, rgb: [[Float]], phase: Int, duration: Double) {
        let size = imageSize(layer.bounds.size)
        guard size.width > 0, size.height > 0 else { return }
        let sameColors = rgb == layer.colors
        let sameSize = size == layer.pixelSize
        if sameColors, sameSize, layer.phase == phase { return }
        if let previous = layer.phase, sameColors, sameSize, duration > 0.001 {
            let images = morph(size: size, colors: rgb, from: previous, to: phase, duration: duration)
            layer.phase = phase
            layer.animateContents(images, duration: duration)
            return
        }
        layer.colors = rgb
        layer.pixelSize = size
        layer.phase = phase
        layer.contents = still(size: size, colors: rgb, phase: phase)
    }
}

extension LoomWallpaperBackground {
    static let device = CGColorSpaceCreateDeviceRGB()

    static func linearColors(top: CGColor, bottom: CGColor) -> ([CGColor], [NSNumber]?) {
        guard let from = bottom.converted(to: device, intent: .defaultIntent, options: nil)?.components, from.count == 4,
              let to = top.converted(to: device, intent: .defaultIntent, options: nil)?.components, to.count == 4 else {
            return ([bottom, top], nil)
        }
        let steps = ramp(from: from, to: to)
        let colors = steps.compactMap { CGColor(colorSpace: device, components: $0.components) }
        guard colors.count == steps.count else { return ([bottom, top], nil) }
        return (colors, steps.map { NSNumber(value: $0.location) })
    }

    static func applyLinear(_ layer: LoomWallpaperLayer, top: CGColor, bottom: CGColor, rotation: CGFloat, curve: LoomCurve? = nil) {
        let g: LoomWallpaperLinear
        if let existing = layer.linear {
            g = existing
        } else {
            g = LoomWallpaperLinear()
            layer.insertSublayer(g, at: 0)
        }
        LoomWallpaperFrame.set(g, layer.bounds, curve: curve)
        let key = (top.components ?? []) + (bottom.components ?? []) + [rotation, layer.bounds.width, layer.bounds.height]
        guard key != g.key, layer.bounds.width > 0, layer.bounds.height > 0 else { return }
        g.key = key
        let (colors, locations) = linearColors(top: top, bottom: bottom)
        g.colors = colors
        g.locations = locations
        let (a, b) = LoomWallpaperLayout.points(size: layer.bounds.size, rotation: rotation)
        g.startPoint = a
        g.endPoint = b
    }

    static func applyPattern(_ layer: LoomWallpaperLayer, image: CGImage?, size: CGSize, tiled: Bool, blend: Bool, opacity: Float, fromBottom: Bool, curve: LoomCurve? = nil) {
        var parts = layer.tiles
        guard let image = image else {
            parts.forEach { $0.removeFromSuperlayer() }
            return
        }
        let height = layer.bounds.height
        let rects = LoomWallpaperLayout.tileRects(bounds: layer.bounds.size, image: size, tiled: tiled).map { r in
            fromBottom ? CGRect(x: r.minX, y: height - r.maxY, width: r.width, height: r.height) : r
        }
        while parts.count > rects.count { parts.removeLast().removeFromSuperlayer() }
        while parts.count < rects.count {
            let p = LoomWallpaperPart()
            p.contentsGravity = .resize
            layer.addSublayer(p)
            parts.append(p)
        }
        let filter: Any? = blend ? "softLightBlendMode" : nil
        for (p, r) in zip(parts, rects) {
            LoomWallpaperFrame.set(p, r, curve: curve)
            if (p.contents as AnyObject?) !== image { p.contents = image }
            if (p.compositingFilter as? String) != (filter as? String) { p.compositingFilter = filter }
            if p.opacity != opacity { p.opacity = opacity }
        }
    }
}

public enum TableBackgroundMode: Equatable {
    case plain
    case color(color: CGColor)
    case gradient(colors: [CGColor], rotation: Int32?)
    case background(image: LoomImage, intensity: Int32?, colors: [CGColor]?, rotation: Int32?)
    case tiled(image: LoomImage)
    public var hasWallpaper: Bool {
        switch self {
        case .plain, .color: return false
        default: return true
        }
    }
}

public func drawBg(_ backgroundMode: TableBackgroundMode, isDark: Bool, bubbled: Bool, rect: NSRect, in ctx: CGContext) {
    func focus(_ size: NSSize) -> NSRect { LoomWallpaperBackground.centered(size, in: NSSize(width: rect.width, height: rect.height)) }
    switch backgroundMode {
    case let .background(image, intensity, colors, rotation):
        let imageSize = LoomWallpaperBackground.filling(rect.size, with: image.size)
        ctx.saveGState()
        if let colors = colors, !colors.isEmpty {
            if isDark {
                ctx.setBlendMode(.normal)
                ctx.clear(focus(imageSize))
                ctx.setFillColor(CGColor.black)
                ctx.fill(focus(imageSize))
                ctx.clip(to: focus(imageSize), mask: image.cgImage!)
            }
            if colors.count > 2 {
                let preview = LoomWallpaperGradient.preview(size: LoomWallpaperBackground.fitting(NSMakeSize(200, 100), in: NSMakeSize(32, 32)), colors: colors)
                ctx.saveGState()
                ctx.translateBy(x: rect.width / 2.0, y: rect.height / 2.0)
                ctx.scaleBy(x: 1, y: -1.0)
                ctx.translateBy(x: -rect.width / 2.0, y: -rect.height / 2.0)
                ctx.draw(preview, in: focus(NSMakeSize(500, 500)))
                ctx.restoreGState()
            } else if colors.count > 1 {
                let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: colors as CFArray, locations: nil)!
                ctx.saveGState()
                ctx.translateBy(x: rect.width / 2.0, y: rect.height / 2.0)
                ctx.rotate(by: CGFloat(rotation ?? 0) * CGFloat.pi / -180.0)
                ctx.translateBy(x: -rect.width / 2.0, y: -rect.height / 2.0)
                ctx.drawLinearGradient(gradient, start: CGPoint(x: 0.0, y: 0.0), end: CGPoint(x: 0.0, y: rect.height), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
                ctx.restoreGState()
            } else if let color = colors.first {
                ctx.setFillColor(color)
                ctx.fill(rect)
            }
        }
        if let colors = colors, !colors.isEmpty {
            if let image = image.cgImage {
                if !isDark {
                    ctx.setBlendMode(.softLight)
                    ctx.setAlpha(CGFloat(abs(intensity ?? 50)) / 100.0)
                }
                ctx.draw(image, in: focus(imageSize))
            }
        } else if let image = image.cgImage {
            ctx.saveGState()
            ctx.translateBy(x: rect.width / 2.0, y: rect.height / 2.0)
            ctx.scaleBy(x: 1, y: -1.0)
            ctx.translateBy(x: -rect.width / 2.0, y: -rect.height / 2.0)
            ctx.draw(image, in: focus(imageSize))
            ctx.restoreGState()
        }
        ctx.restoreGState()
    case let .color(color):
        ctx.setFillColor(color)
        ctx.fill(rect)
    case let .gradient(colors, rotation):
        if bubbled {
            if colors.count > 2 {
                let preview = LoomWallpaperGradient.preview(size: LoomWallpaperBackground.fitting(rect.size, in: NSMakeSize(32, 32)), colors: colors)
                ctx.saveGState()
                ctx.translateBy(x: rect.width / 2.0, y: rect.height / 2.0)
                ctx.scaleBy(x: 1, y: -1.0)
                ctx.translateBy(x: -rect.width / 2.0, y: -rect.height / 2.0)
                ctx.draw(preview, in: NSRect(origin: .zero, size: rect.size))
                ctx.restoreGState()
            } else {
                let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: Array(colors.reversed()) as CFArray, locations: nil)!
                ctx.saveGState()
                ctx.translateBy(x: rect.width / 2.0, y: rect.height / 2.0)
                ctx.rotate(by: CGFloat(rotation ?? 0) * CGFloat.pi / -180.0)
                ctx.translateBy(x: -rect.width / 2.0, y: -rect.height / 2.0)
                ctx.drawLinearGradient(gradient, start: CGPoint(x: 0.0, y: 0.0), end: CGPoint(x: 0.0, y: rect.height), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
                ctx.restoreGState()
            }
        }
    default:
        break
    }
}
