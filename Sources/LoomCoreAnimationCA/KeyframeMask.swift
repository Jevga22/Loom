import LoomCore
import QuartzCore

public enum LoomKeyframeMask {
    public static let name = "loom.kf.mask"
    private static let noActions: [String: CAAction] = ["position": NSNull(), "bounds": NSNull(), "backgroundColor": NSNull(), "cornerRadius": NSNull(), "onOrderIn": NSNull(), "onOrderOut": NSNull()]
    private static let black = CGColor(gray: 0, alpha: 1)

    public static func apply(_ k: LoomKeyframes, to l: CALayer, name: String = name, ySign: Double = 1, make: (String, [Any], Bool, String) -> CAAnimation) {
        guard l.mask == nil || l.mask?.name == name else { return }
        let mask = l.mask ?? CALayer()
        mask.name = name
        mask.actions = noActions
        if #available(macOS 10.15, *) { mask.cornerCurve = k.maskContinuous ? .continuous : (k.maskCircular ? .circular : l.cornerCurve) }
        let ring = k.maskInverted ? invertedMaskRing(k, bounds: l.bounds) : 0
        mask.backgroundColor = k.maskInverted ? nil : black
        mask.borderColor = k.maskInverted ? black : nil
        mask.borderWidth = CGFloat(ring)
        let width = k.values["maskWidth"]?.last ?? Double(l.bounds.width), height = k.values["maskHeight"]?.last ?? Double(l.bounds.height)
        mask.bounds = CGRect(x: 0, y: 0, width: max(0, width) + 2 * ring, height: max(0, height) + 2 * ring)
        mask.position = CGPoint(x: l.bounds.midX + CGFloat(k.values["maskX"]?.last ?? 0), y: l.bounds.midY + CGFloat((k.values["maskY"]?.last ?? 0) * ySign))
        mask.cornerRadius = CGFloat(max(0, k.values["maskRadius"]?.last ?? 0) + ring)
        if l.mask !== mask { l.mask = mask }
        let paths: [(String, String, Bool, Double)] = [("maskWidth", "bounds.size.width", false, 2 * ring), ("maskHeight", "bounds.size.height", false, 2 * ring), ("maskRadius", "cornerRadius", false, ring), ("maskX", "position.x", true, 0), ("maskY", "position.y", true, 0)]
        for (track, path, offset, grow) in paths {
            guard let values = k.values[track] else { continue }
            let last = values.last ?? 0
            let sign = track == "maskY" ? ySign : 1
            let numbers = values.map { NSNumber(value: offset ? ($0 - last) * sign : max(0, $0) + grow) }
            mask.add(make(path, numbers, offset, track), forKey: "loom.kf." + track)
        }
    }

    private static func invertedMaskRing(_ k: LoomKeyframes, bounds: CGRect) -> Double {
        let shifts = (k.values["maskX"] ?? []) + (k.values["maskY"] ?? [])
        return Double(bounds.width + bounds.height) + 2 * (shifts.map(abs).max() ?? 0)
    }
}
