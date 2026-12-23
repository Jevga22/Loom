import Foundation
import LoomCore

enum ReorderLiftMath {
    enum SlideCurve: Equatable {
        case strip
        case row

        var duration: Double {
            switch self {
            case .strip: return 0.2
            case .row: return 0.25
            }
        }

        var timingName: String {
            switch self {
            case .strip: return "easeOut"
            case .row: return "default"
            }
        }
    }

    static func displacement(from position: CGPoint, to target: CGPoint) -> CGPoint {
        CGPoint(x: position.x - target.x, y: position.y - target.y)
    }

    static func shiftedOrigin(_ origin: CGPoint, by offset: CGPoint) -> CGPoint {
        CGPoint(x: origin.x - offset.x, y: origin.y - offset.y)
    }

    static func slideCurve(hold: Bool) -> SlideCurve {
        hold ? .strip : .row
    }

    static func isNonReorderableControl(_ kind: NodeKind) -> Bool {
        kind == .toggle || kind == .slider || kind == .stepSlider || kind == .textField
    }

    static func unionSlotRect(_ frames: [CGRect]) -> CGRect? {
        var result: CGRect?
        for frame in frames {
            result = result.map { $0.union(frame) } ?? frame
        }
        return result
    }
}
