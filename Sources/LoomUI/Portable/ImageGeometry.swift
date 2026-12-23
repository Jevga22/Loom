import Foundation

public enum LoomImageTransform {
    public static func slice(_ mode: String) -> NSEdgeInsets? {
        guard mode.hasPrefix("slice") else { return nil }
        return insets(mode.dropFirst(5))
    }

    public static func nine(_ mode: String) -> NSEdgeInsets? {
        guard mode.hasPrefix("nine") else { return nil }
        return insets(mode.dropFirst(4))
    }

    static func insets(_ args: Substring) -> NSEdgeInsets {
        let v = args.split(whereSeparator: { $0 == " " || $0 == "," }).compactMap { Double($0) }.map { CGFloat(max(0, $0)) }
        switch v.count {
        case 1: return NSEdgeInsets(top: v[0], left: v[0], bottom: v[0], right: v[0])
        case 2: return NSEdgeInsets(top: v[0], left: v[1], bottom: v[0], right: v[1])
        case 4: return NSEdgeInsets(top: v[0], left: v[1], bottom: v[2], right: v[3])
        default: return NSEdgeInsets()
        }
    }

    public static func contentsCenter(_ insets: NSEdgeInsets, imageSize: CGSize) -> CGRect {
        guard imageSize.width > 0, imageSize.height > 0 else { return CGRect(x: 0, y: 0, width: 1, height: 1) }
        var r = CGRect(x: 0, y: 0, width: 1, height: 1)
        if insets.left > 0 || insets.right > 0 {
            r.origin.x = (insets.left + 0.49) / imageSize.width
            r.size.width = (imageSize.width - (insets.left + insets.right + 1) + 0.02) / imageSize.width
        }
        if insets.top > 0 || insets.bottom > 0 {
            r.origin.y = (insets.top + 0.49) / imageSize.height
            r.size.height = (imageSize.height - (insets.top + insets.bottom + 1) + 0.02) / imageSize.height
        }
        return r
    }

    static func forEachSlice(_ imageSize: CGSize, in bounds: CGRect, insets: NSEdgeInsets, _ draw: (CGRect, CGRect) -> Void) {
        let iw = imageSize.width, ih = imageSize.height
        let l = min(insets.left, iw), r = min(insets.right, iw - l), t = min(insets.top, ih), b = min(insets.bottom, ih - t)
        let sx = [0, l, iw - r, iw], sy = [0, t, ih - b, ih]
        let dx = [bounds.minX, bounds.minX + l, bounds.maxX - r, bounds.maxX], dyTop = [0, t, bounds.height - b, bounds.height]
        for row in 0..<3 {
            for col in 0..<3 {
                let sw = sx[col + 1] - sx[col], sh = sy[row + 1] - sy[row]
                let dw = dx[col + 1] - dx[col], dh = dyTop[row + 1] - dyTop[row]
                guard sw > 0, sh > 0, dw > 0, dh > 0 else { continue }
                let kx = dw / sw, ky = dh / sh
                let dest = CGRect(x: dx[col], y: bounds.maxY - dyTop[row + 1], width: dw, height: dh)
                draw(dest, CGRect(x: dest.minX - sx[col] * kx, y: dest.maxY + sy[row] * ky - ih * ky, width: iw * kx, height: ih * ky))
            }
        }
    }

    public static func drawRect(_ imageSize: CGSize, in bounds: CGRect, mode: String) -> CGRect {
        guard imageSize.width > 0, imageSize.height > 0 else { return bounds }
        switch mode {
        case "stretch", "resize":
            return bounds
        case "center":
            return CGRect(x: bounds.midX - imageSize.width / 2, y: bounds.midY - imageSize.height / 2, width: imageSize.width, height: imageSize.height)
        case "fit", "aspect":
            let k = min(bounds.width / imageSize.width, bounds.height / imageSize.height)
            let w = imageSize.width * k, h = imageSize.height * k
            return CGRect(x: bounds.midX - w / 2, y: bounds.midY - h / 2, width: w, height: h)
        default:
            let k = max(bounds.width / imageSize.width, bounds.height / imageSize.height)
            let w = imageSize.width * k, h = imageSize.height * k
            return CGRect(x: bounds.midX - w / 2, y: bounds.midY - h / 2, width: w, height: h)
        }
    }

    static func clips(_ mode: String) -> Bool { mode == "center" || mode == "fill" || mode == "aspectFill" }

    static func placement(_ natural: CGSize, in rect: CGRect, mode: String, radius: CGFloat) -> (target: CGRect, source: CGRect)? {
        guard slice(mode) == nil, nine(mode) == nil else { return nil }
        let bounds = CGRect(origin: .zero, size: rect.size)
        let full = drawRect(natural, in: bounds, mode: mode.isEmpty ? "fit" : mode)
        let shown = radius > 0 || clips(mode) ? full.intersection(bounds) : full
        guard full.width > 0, full.height > 0, !shown.isNull, radius == 0 || shown == bounds else { return nil }
        let source = CGRect(x: (shown.minX - full.minX) / full.width, y: (full.maxY - shown.maxY) / full.height, width: shown.width / full.width, height: shown.height / full.height)
        let target = CGRect(x: rect.minX + shown.minX, y: rect.minY + bounds.maxY - shown.maxY, width: shown.width, height: shown.height)
        return (target, source)
    }

    public static func inverseOrientationTransform(rawValue: UInt32, width: Double, height: Double) -> (a: Double, b: Double, c: Double, d: Double, tx: Double, ty: Double) {
        switch rawValue {
        case 2: return (-1, 0, 0, 1, width, 0)
        case 3: return (-1, 0, 0, -1, width, height)
        case 4: return (1, 0, 0, -1, 0, height)
        case 5: return (0, -1, -1, 0, width, height)
        case 6: return (0, 1, -1, 0, width, 0)
        case 7: return (0, 1, 1, 0, 0, 0)
        case 8: return (0, -1, 1, 0, 0, height)
        default: return (1, 0, 0, 1, 0, 0)
        }
    }
}
