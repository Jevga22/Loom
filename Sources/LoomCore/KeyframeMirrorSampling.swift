import Foundation

public enum LoomKeyframeMirrorSampling {
    public static let keyPrefix = "loom.mirror."
    public static let maskName = "loom.mirror.mask"
    public static let transformTracks = ["x", "y", "scale", "scaleX", "scaleY", "rotation"]
    public static let keys = [
        keyPrefix + "transform",
        keyPrefix + "opacity",
        keyPrefix + "cornerRadius",
        keyPrefix + "blur"
    ] + LoomKeyframes.maskTracks.map { keyPrefix + $0 }

    public struct TransformSample: Equatable {
        public let x: Double
        public let y: Double
        public let scaleX: Double
        public let scaleY: Double
        public let angleRadians: Double

        public init(x: Double, y: Double, scaleX: Double, scaleY: Double, angleRadians: Double) {
            self.x = x
            self.y = y
            self.scaleX = scaleX
            self.scaleY = scaleY
            self.angleRadians = angleRadians
        }
    }

    public struct TransformPlan: Equatable {
        public let samples: [TransformSample]
        public let track: String?
        public let times: [Double]?

        public init(samples: [TransformSample], track: String?, times: [Double]?) {
            self.samples = samples
            self.track = track
            self.times = times
        }
    }

    public static func sample(_ values: [Double], times: [Double]?, at fraction: Double) -> Double {
        guard values.count > 1 else { return values.first ?? 0 }
        let keyTimes = times?.count == values.count ? times! : (0..<values.count).map { Double($0) / Double(values.count - 1) }
        if fraction <= keyTimes[0] { return values[0] }
        for i in 1..<values.count where fraction <= keyTimes[i] {
            let span = keyTimes[i] - keyTimes[i - 1]
            let t = span > 0 ? (fraction - keyTimes[i - 1]) / span : 1
            return values[i - 1] + (values[i] - values[i - 1]) * t
        }
        return values[values.count - 1]
    }

    public static func clampedDuration(_ duration: Double, maximum: Double) -> Double {
        min(duration, maximum)
    }

    public static func clampedRepeats(_ repeatCount: Float, maximum: Float) -> Float {
        min(repeatCount, maximum)
    }

    public static func clampedDelay(_ delay: Double, maximum: Double) -> Double {
        min(delay, maximum)
    }

    public static func clampedOpacities(_ opacities: [Double], modelOpacity: Double) -> [Double] {
        opacities.map { min(1, max(0, $0)) * modelOpacity }
    }

    public static func clampedCornerRadii(_ radii: [Double]) -> [Double] {
        radii.map { max(0, $0) }
    }

    public static func clampedBlurRadii(_ radii: [Double], maximumBlur: Double) -> [Double] {
        radii.map { min(maximumBlur, max(0, $0)) }
    }

    public static func transformPlan(for k: LoomKeyframes, flippedSuperview: Bool) -> TransformPlan? {
        let present = transformTracks.filter { k.values[$0] != nil }
        guard !present.isEmpty else { return nil }
        let ySign: Double = flippedSuperview ? 1 : -1
        let counts = present.compactMap { k.values[$0]?.count }
        let count = counts.max() ?? 2
        let uniform = counts.allSatisfy { $0 == count }
        let times = uniform && k.times?.count == count ? k.times : nil
        let fractions = (0..<count).map { times?[$0] ?? Double($0) / Double(max(1, count - 1)) }
        func value(_ track: String, _ i: Int, _ fallback: Double) -> Double {
            guard let values = k.values[track] else { return fallback }
            return uniform ? values[i] : sample(values, times: k.times?.count == values.count ? k.times : nil, at: fractions[i])
        }
        let samples: [TransformSample] = (0..<count).map { i in
            let scale = value("scale", i, 1)
            let sx = scale * value("scaleX", i, 1)
            let sy = scale * value("scaleY", i, 1)
            let angle = value("rotation", i, 0) * .pi / 180 * ySign
            return TransformSample(
                x: value("x", i, 0),
                y: value("y", i, 0) * ySign,
                scaleX: sx,
                scaleY: sy,
                angleRadians: angle
            )
        }
        return TransformPlan(samples: samples, track: present.count == 1 ? present[0] : nil, times: times)
    }

    public static func maskYSign(flippedSuperview: Bool, down: Double) -> Double {
        let ySign: Double = flippedSuperview ? 1 : -1
        return ySign * (down < 0 ? -1 : 1)
    }
}
