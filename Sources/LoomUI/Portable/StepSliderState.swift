import Foundation
import LoomCore

enum LoomStepSliderMotion {
    enum Lens: Equatable {
        case unchanged
        case remove
        case update
    }

    static let settle = LoomCurve(kind: .bezier(0.5, 1 + 0.4 / 3, 1, 1), duration: 0.35, delay: 0)
    static let applyDelay: TimeInterval = 0.42
    static let commitHold: TimeInterval = 1
    static let lensDuration: TimeInterval = 0.4
    static let fadeDuration: TimeInterval = 0.2
    static let sampleTimes = (0...60).map { Double($0) / 60 }
    fileprivate static let samples = sampleTimes.map { CGFloat(settle.progress(at: $0 * settle.duration)) }
}

struct LoomStepSliderSettle: Equatable {
    struct DotTrack: Equatable {
        var passed: [Bool] = []
        var times: [Double] = [0]
    }

    let from: CGFloat
    let to: CGFloat
    let begin: TimeInterval

    var positions: [CGFloat] { LoomStepSliderMotion.samples.map { from + (to - from) * $0 } }

    func position(at time: TimeInterval) -> CGFloat {
        from + (to - from) * CGFloat(LoomStepSliderMotion.settle.progress(at: time - begin))
    }

    func dotTrack(_ index: Int) -> DotTrack? {
        var track = DotTrack()
        for (time, position) in zip(LoomStepSliderMotion.sampleTimes, positions) {
            let passed = LoomStepSliderGeometry.isPassed(index, at: position)
            guard track.passed.last != passed else { continue }
            if !track.passed.isEmpty { track.times.append(time) }
            track.passed.append(passed)
        }
        guard track.passed.count > 1 else { return nil }
        track.times.append(1)
        return track
    }
}

struct LoomStepSliderState {
    struct Release: Equatable {
        let from: CGFloat
        let index: Int
        let changes: Bool
    }

    private struct Press {
        var position: CGFloat
        let lifted: Bool
    }

    private(set) var current = 0
    private var settle: LoomStepSliderSettle?
    private var press: Press?
    private var committed: (value: Int, until: TimeInterval)?
    private var hostCurrent = 0
    private var count = 0
    private var shown = false

    var tracking: Bool { press != nil }
    var lifted: Bool { press?.lifted == true }
    var dragPosition: CGFloat? { press?.position }
    var target: CGFloat { press?.position ?? CGFloat(current) }

    func lens(installed: Bool, reduceMotion: Bool, enabled: @autoclosure () -> Bool) -> LoomStepSliderMotion.Lens {
        guard !reduceMotion else { return .remove }
        guard lifted || installed else { return .unchanged }
        guard count > 0, enabled() else { return .remove }
        return .update
    }

    func position(at time: TimeInterval) -> CGFloat { settle?.position(at: time) ?? target }

    func settle(at time: TimeInterval) -> LoomStepSliderSettle? {
        settle.flatMap { time < $0.begin + LoomStepSliderMotion.settle.duration ? $0 : nil }
    }

    mutating func show(_ value: Double, count: Int, changed: Bool, at time: TimeInterval) -> Bool {
        self.count = count
        hostCurrent = LoomStepSliderGeometry.index(of: value, count: count)
        var next = hostCurrent
        if let held = committed {
            if hostCurrent == held.value || time > held.until || held.value >= count { committed = nil } else { next = held.value }
        }
        guard changed || next != current || !shown else { return false }
        shown = true
        current = next
        if !tracking { settle = nil }
        return true
    }

    mutating func press(at point: CGPoint, in geometry: LoomStepSliderGeometry, lifts: Bool, reduceMotion: Bool, time: TimeInterval) -> CGFloat? {
        guard geometry.count > 0, geometry.pressArea.contains(point) else { return nil }
        let from = position(at: time)
        committed = nil
        press = Press(position: geometry.position(atX: point.x), lifted: lifts && !reduceMotion)
        current = Int(target.rounded())
        move(from: from, reduceMotion: reduceMotion, time: time)
        return from
    }

    mutating func drag(toX x: CGFloat, in geometry: LoomStepSliderGeometry) -> Bool {
        guard tracking, geometry.count > 0 else { return false }
        settle = nil
        press?.position = geometry.position(atX: x)
        current = Int(target.rounded())
        return true
    }

    mutating func release(reduceMotion: Bool, time: TimeInterval) -> Release? {
        guard tracking else { return nil }
        guard count > 0 else {
            _ = cancelPress()
            return nil
        }
        let from = position(at: time)
        current = min(max(Int(target.rounded()), 0), count - 1)
        press = nil
        move(from: from, reduceMotion: reduceMotion, time: time)
        let changes = hostCurrent != current
        committed = changes ? (current, time + LoomStepSliderMotion.applyDelay + LoomStepSliderMotion.commitHold) : nil
        return Release(from: from, index: current, changes: changes)
    }

    mutating func cancelPress() -> Bool {
        guard tracking else { return false }
        press = nil
        current = hostCurrent
        settle = nil
        return true
    }

    mutating func dropCommit() { committed = nil }

    mutating func step(_ delta: Int) -> Int? {
        guard count > 0 else { return nil }
        let next = min(count - 1, max(0, current + delta))
        guard next != current else { return nil }
        committed = nil
        current = next
        settle = nil
        return next
    }

    private mutating func move(from position: CGFloat, reduceMotion: Bool, time: TimeInterval) {
        settle = abs(position - target) > 0.001 && !reduceMotion ? LoomStepSliderSettle(from: position, to: target, begin: time) : nil
    }
}
