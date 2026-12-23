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

    enum Stage: Equatable {
        case morphology(CGFloat)
        case blur(CGFloat)
        case matrix(gain: CGFloat, bias: CGFloat, red: CGFloat, green: CGFloat, blue: CGFloat)
        case clamp
    }

    func filters<Filter>(tint: () -> [CGFloat]?, make: (Stage) -> Filter?) -> [Filter]? {
        var chain: [Filter] = []
        if radius != 0 {
            guard let filter = make(.morphology(radius)) else { return nil }
            chain.append(filter)
        }
        if blur > 0 {
            guard let filter = make(.blur(blur)) else { return nil }
            chain.append(filter)
        }
        if let ramp = threshold {
            guard let matrix = make(.matrix(gain: ramp.gain, bias: ramp.bias, red: 0, green: 0, blue: 0)),
                  let clamp = make(.clamp) else { return nil }
            chain.append(matrix)
            chain.append(clamp)
        }
        guard let rgba = tint(), rgba.count == 4 else { return nil }
        let color = tintMatrix(alpha: rgba[3])
        guard let filter = make(.matrix(gain: color.gain, bias: color.bias, red: rgba[0], green: rgba[1], blue: rgba[2])) else { return nil }
        chain.append(filter)
        return chain
    }
}
