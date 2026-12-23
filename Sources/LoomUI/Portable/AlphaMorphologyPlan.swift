import Foundation
import LoomCore

struct AlphaMorphologyPlan {
    let radius: CGFloat
    let blur: CGFloat
    let threshold: (gain: CGFloat, bias: CGFloat)?
    let invert: Bool

    static func limit(blur: CGFloat, trust: LoomTrust) -> CGFloat {
        min(blur, trust == .untrusted ? 8 : 64)
    }

    init?(value: Value, limit: CGFloat) {
        guard case let .record(fields) = value else { return nil }
        func number(_ key: String, default fallback: CGFloat, range: ClosedRange<CGFloat>) -> CGFloat {
            guard let v = fields[key]?.asDouble, v.isFinite else { return fallback }
            return min(range.upperBound, max(range.lowerBound, CGFloat(v)))
        }
        radius = number("radius", default: 0, range: -limit...limit)
        blur = number("blur", default: 0, range: 0...limit)
        if fields["threshold"]?.asDouble != nil {
            let cutoff = number("threshold", default: 0.5, range: 0...1)
            let width = number("softness", default: 1 / 255, range: (1 / 255)...1)
            threshold = (1 / width, 0.5 - cutoff / width)
        } else {
            threshold = nil
        }
        invert = fields["invert"]?.isTruthy == true
    }

    func tintMatrix(alpha: CGFloat) -> (gain: CGFloat, bias: CGFloat) {
        invert ? (-alpha, alpha) : (alpha, 0)
    }
}
