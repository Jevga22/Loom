import CLoomBridge
import Foundation

public struct LoomTransition {
    private let enterText: Substring
    private let exitText: Substring?

    public init(_ text: String) {
        if text == "none" {
            enterText = "none"
            exitText = "none"
            return
        }
        let (enter, exit) = Substring(text).cut(at: "|")
        enterText = enter
        exitText = exit?.isEmpty == false ? exit : nil
    }

    public var enter: Side { Side(enterText) }
    public var exit: Side? { exitText.map(Side.init) }
    public var hasExit: Bool { exitText != nil }

    public static func entering(_ element: Element, holdsLayer: (Element) -> Bool) -> Side? {
        var parent = element.style.transition.isEmpty ? element.parent : nil
        while let current = parent {
            if current.style.transition == "none" { return nil }
            parent = holdsLayer(current) ? nil : current.parent
        }
        let side = LoomTransition(element.style.transition).enter
        return side.name == "none" ? nil : side
    }

    public struct Side: Equatable {
        public enum Curve: String {
            case linear, easeIn, easeOut, easeOutCirc, easeInOut, spring
        }

        public let name: Substring
        public let scale: CGFloat?
        public let duration: Double?
        public let curve: Curve?
        public let offset: CGPoint?
        public let blurRadius: CGFloat?
        public let blurDuration: Double?
        public let sinksBelowSiblings: Bool
        public let lifts: Bool
        public let isImmediate: Bool

        private static let curves: [Curve?] = [nil, .linear, .easeIn, .easeOut, .easeInOut, nil, .easeOutCirc, .spring]

        init(_ text: Substring) {
            let raw = loom_transition_side(String(text), text.utf8.count)
            name = text[..<text.utf8.index(text.startIndex, offsetBy: raw.name)]
            scale = raw.hasScale ? raw.scale : nil
            duration = raw.hasDuration ? raw.duration : nil
            curve = Self.curves[Int(raw.curve)]
            offset = raw.hasOffset ? CGPoint(x: raw.x, y: raw.y) : nil
            blurRadius = raw.hasBlur ? raw.blur : nil
            blurDuration = raw.hasBlurDuration ? raw.blurDuration : nil
            sinksBelowSiblings = raw.sinks
            lifts = raw.lifts
            isImmediate = raw.immediate
        }
    }
}

public extension Element {
    var isRealizedRow: Bool {
        var row = self, isTop = dirty.contains(.created), isInserted = dirty.contains(.inserted)
        while let parent = row.parent {
            if parent.isLazy { return row.dirty.contains(.created) && !row.dirty.contains(.inserted) || isTop && !isInserted }
            row = parent
            if !row.kind.isTransparent { isTop = false }
            if row.dirty.contains(.inserted) { isInserted = true }
        }
        return false
    }

    func showsRow(_ row: Element) -> Bool { reorderIndex(of: row).map(renderedRange.contains) == true }
}

public extension ElementStyle {
    var ownFade: LoomCurve? { transition == "fade" || transition == "opacity" ? animationCurve : nil }
}

public enum LoomExit {
    case transition(LoomTransition.Side, Element)
    case own(LoomCurve)
    case timed(Double)

    public init?(_ element: Element, root: Element, ownFade: @autoclosure () -> LoomCurve?, animation: Double) {
        var current: Element? = element
        while let x = current {
            if let side = LoomTransition(x.style.transition).exit {
                self = .transition(side, x)
                return
            }
            if x === root { break }
            current = x.parent
        }
        if let own = ownFade() {
            self = .own(own)
        } else if animation > 0 {
            self = .timed(animation)
        } else {
            return nil
        }
    }
}

private extension Substring {
    func cut(at separator: Unicode.Scalar) -> (head: Substring, tail: Substring?) {
        guard let index = utf8.firstIndex(of: UInt8(ascii: separator)) else { return (self, nil) }
        return (self[..<index], self[utf8.index(after: index)...])
    }
}
