import Foundation

public struct LoomKeyframeMaskPlan: Equatable {
    public enum Corner {
        case continuous
        case circular
        case inherited
    }

    public struct Track: Equatable {
        public let name: String
        public let path: String
        public let values: [Double]
        public let additive: Bool
    }

    public static let name = "loom.kf.mask"

    public let bounds: CGRect
    public let position: CGPoint
    public let radius: Double
    public let ring: Double
    public let inverted: Bool
    public let corner: Corner
    public let tracks: [Track]

    public init(_ k: LoomKeyframes, bounds layer: CGRect, ySign: Double = 1) {
        func last(_ track: String) -> Double? { k.values[track]?.last }
        let shifts = (k.values["maskX"] ?? []) + (k.values["maskY"] ?? [])
        let ring = k.maskInverted ? Double(layer.width + layer.height) + 2 * (shifts.map(abs).max() ?? 0) : 0
        self.ring = ring
        inverted = k.maskInverted
        corner = k.maskContinuous ? .continuous : k.maskCircular ? .circular : .inherited
        bounds = CGRect(x: 0, y: 0, width: max(0, last("maskWidth") ?? Double(layer.width)) + 2 * ring,
                        height: max(0, last("maskHeight") ?? Double(layer.height)) + 2 * ring)
        position = CGPoint(x: layer.midX + CGFloat(last("maskX") ?? 0), y: layer.midY + CGFloat((last("maskY") ?? 0) * ySign))
        radius = max(0, last("maskRadius") ?? 0) + ring
        func size(_ name: String, _ path: String, grow: Double) -> Track? {
            k.values[name].map { Track(name: name, path: path, values: $0.map { max(0, $0) + grow }, additive: false) }
        }
        func shift(_ name: String, _ path: String, sign: Double) -> Track? {
            k.values[name].map { values in
                Track(name: name, path: path, values: values.map { ($0 - (values.last ?? 0)) * sign }, additive: true)
            }
        }
        tracks = [
            size("maskWidth", "bounds.size.width", grow: 2 * ring),
            size("maskHeight", "bounds.size.height", grow: 2 * ring),
            size("maskRadius", "cornerRadius", grow: ring),
            shift("maskX", "position.x", sign: 1),
            shift("maskY", "position.y", sign: ySign),
        ].compactMap { $0 }
    }
}
