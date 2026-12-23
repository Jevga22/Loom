import Foundation
import LoomCore

struct LoomSegmentsContent<Ink: Equatable> {
    enum Tracking: Equatable {
        case continues
        case restarts
        case forgetsPosition
    }

    struct Change: Equatable {
        let rebuildsLabels: Bool
        let resets: Bool
        let tracking: Tracking
    }

    var titles: [String] = []
    var icons: [[String]] = []
    var compact = false
    var compactStyle: LoomCompactSegmentStyle?
    var ink: Ink?
    var inactiveInk: Ink?
    var overlapping = false
    var options: Value = .null

    static func icons(_ names: [[String]]) -> [[String]] {
        names.contains { !$0.isEmpty } ? names : []
    }

    static func tintAlpha(tinted: Bool, dark: Bool) -> CGFloat {
        tinted ? 0.15 : dark ? 0.1 : 0.075
    }

    mutating func forgetDecorations() {
        icons = []
        options = .null
    }

    mutating func update(to next: Self, index: Int?, selected: Int?, isTracking: Bool) -> Change {
        defer { self = next }
        let optionsChanged = options != next.options
        let tracking: Tracking
        if optionsChanged || (next.overlapping && index != selected && isTracking) {
            tracking = .restarts
        } else if isTracking, next.titles.count < titles.count {
            tracking = .forgetsPosition
        } else {
            tracking = .continues
        }
        return Change(
            rebuildsLabels: titles != next.titles || icons != next.icons || compact != next.compact || compactStyle != next.compactStyle
                || inactiveInk != next.inactiveInk || ink != next.ink,
            resets: next.overlapping && (optionsChanged || !overlapping),
            tracking: tracking)
    }
}

struct LoomSegmentIconLoad {
    private(set) var scale: CGFloat = 0
    private(set) var generation = 0

    mutating func begin(scale: CGFloat) -> Int? {
        guard self.scale != scale else { return nil }
        cancel()
        self.scale = scale
        return generation
    }

    mutating func cancel() {
        generation += 1
    }
}

enum LoomSegmentIcons {
    static func reuse(_ current: [String], for wanted: [String]) -> (kept: [Int?], unused: [Int]) {
        var unused = Array(current.indices)
        let kept = wanted.map { name -> Int? in
            guard let place = unused.firstIndex(where: { current[$0] == name }) else { return nil }
            return unused.remove(at: place)
        }
        return (kept, unused)
    }
}
