import Foundation
import LoomCore

struct LoomHostedStarts {
    static let minimumRemaining: CGFloat = 0.25
    let dwell: Double
    private let now: Double
    private(set) var budget: Int

    init(dwell: Double, budget: Int, clock: () -> Double) {
        self.dwell = dwell
        self.budget = dwell > 0 ? budget : .max
        now = dwell > 0 ? clock() : 0
    }

    mutating func admits(since: inout Double, leaves: Bool) -> Bool {
        if since == 0 { since = now }
        guard now - since >= dwell, budget > 0, !leaves else { return false }
        budget -= 1
        return true
    }

    static func leaves(_ rect: CGRect, visible: CGRect, velocity: CGPoint) -> Bool {
        var remaining = CGFloat.greatestFiniteMagnitude
        if velocity.y > 0 { remaining = min(remaining, (rect.maxY - visible.minY) / velocity.y) }
        if velocity.y < 0 { remaining = min(remaining, (visible.maxY - rect.minY) / -velocity.y) }
        if velocity.x > 0 { remaining = min(remaining, (rect.maxX - visible.minX) / velocity.x) }
        if velocity.x < 0 { remaining = min(remaining, (visible.maxX - rect.minX) / -velocity.x) }
        return remaining < minimumRemaining
    }
}

struct LoomHostedScrollOrigins {
    private var known: [(id: ObjectIdentifier, origin: CGPoint?)] = []
    private var recent = 0

    mutating func origin(of id: ObjectIdentifier, measure: () -> CGPoint?) -> CGPoint? {
        if recent < known.count, known[recent].id == id { return known[recent].origin }
        if let index = known.firstIndex(where: { $0.id == id }) {
            recent = index
            return known[index].origin
        }
        recent = known.count
        known.append((id, measure()))
        return known[recent].origin
    }
}

enum LoomHostedPlayback {
    static func area(_ visible: CGRect, playing: Bool) -> CGRect {
        playing ? visible.insetBy(dx: -visible.width * 0.5, dy: -max(200, visible.height * 0.5)) : visible
    }

    static func isUnchanged(_ rect: CGRect, playing: Bool, visible: CGRect, previous: CGRect) -> Bool {
        if playing { return covers(area(previous, playing: true), rect) && covers(area(visible, playing: true), rect) }
        return !rect.intersects(previous) && !rect.intersects(visible)
    }

    private static func covers(_ area: CGRect, _ rect: CGRect) -> Bool {
        rect.minX >= area.minX && rect.minY >= area.minY && rect.maxX <= area.maxX && rect.maxY <= area.maxY
    }

    static func scrollOrigin(zero: CGPoint, unit: CGPoint) -> CGPoint? {
        abs(unit.x - zero.x - 1) < 0.0001 && abs(unit.y - zero.y - 1) < 0.0001 ? zero : nil
    }

    static func shows(_ target: Element, in visible: CGRect, rect: (Element) -> CGRect) -> Bool {
        guard !target.style.hidden else { return false }
        var visible = visible
        var ancestor = target.layoutParent
        while let parent = ancestor {
            if parent.style.hidden { return false }
            if parent.kind.isScroll {
                visible = visible.intersection(rect(parent))
                if visible.isEmpty { return false }
            }
            ancestor = parent.layoutParent
        }
        return !rect(target).intersection(visible).isEmpty
    }

    static func attachedContent<Layer: AnyObject>(of layer: Layer, to root: Layer, parent: (Layer) -> Layer?, isHidden: (Layer) -> Bool, isContent: (Layer) -> Bool) -> Layer? {
        var content: Layer?
        var current: Layer? = layer
        while let layer = current {
            if layer === root { return content ?? root }
            if isHidden(layer) { return nil }
            if content == nil, isContent(layer) { content = layer }
            current = parent(layer)
        }
        return nil
    }
}
