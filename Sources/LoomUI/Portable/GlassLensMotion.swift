import Foundation
import LoomCore

enum GlassLensMotion {
    static func startTime(receipt: Double, replaying: Bool, grid: MetalGlassSegmentedLens.FrameGrid?, timerTime: @autoclosure () -> Double?) -> Double? {
        if replaying { return receipt }
        guard let grid else { return timerTime() }
        let target = grid.target(after: receipt, frames: 0)
        return grid.delivered(target) ? target : nil
    }

    static func spring(centerDelta: Double, from: Double, to: Double) -> MetalGlassSpring {
        if abs(centerDelta) > 1 { return .move }
        if to > from { return .lift }
        if to < from { return .drop }
        return .move
    }
}

struct LoomGlassLensSprings {
    private var x = MetalGlassSpringValue(0)
    private var y = MetalGlassSpringValue(0)
    private var width = MetalGlassSpringValue(0)
    private var height = MetalGlassSpringValue(0)
    private var progress = MetalGlassSpringValue(0)
    private var queued: [(receipt: Double, frame: CGRect, progress: Double)] = []
    private(set) var isPlaced = false

    mutating func place(_ frame: CGRect, progress: Double) {
        x = MetalGlassSpringValue(Double(frame.minX))
        y = MetalGlassSpringValue(Double(frame.minY))
        width = MetalGlassSpringValue(Double(frame.width))
        height = MetalGlassSpringValue(Double(frame.height))
        self.progress = MetalGlassSpringValue(progress)
        queued = []
        isPlaced = true
    }

    mutating func move(to frame: CGRect, progress: Double, receipt: Double) {
        queued.append((receipt, frame, progress))
    }

    mutating func startQueued(replaying: Bool, grid: @autoclosure () -> MetalGlassSegmentedLens.FrameGrid?, timerTime: @autoclosure () -> Double?) {
        while let next = queued.first,
              let start = GlassLensMotion.startTime(receipt: next.receipt, replaying: replaying, grid: grid(), timerTime: timerTime()) {
            queued.removeFirst()
            retarget(next.frame, progress: next.progress, at: start)
        }
    }

    private mutating func retarget(_ frame: CGRect, progress goal: Double, at time: Double) {
        let center = x.value(at: time) + width.value(at: time) / 2
        let spring = GlassLensMotion.spring(centerDelta: center - (Double(frame.minX) + Double(frame.width) / 2), from: progress.target, to: goal)
        let quantum = MetalGlassPress.clockStep
        x.retarget(Double(frame.minX), spring: spring, at: time, quantum: quantum)
        y.retarget(Double(frame.minY), spring: spring, at: time, quantum: quantum)
        width.retarget(Double(frame.width), spring: spring, at: time, quantum: quantum)
        height.retarget(Double(frame.height), spring: spring, at: time, quantum: quantum)
        progress.retarget(goal, spring: spring, at: time, quantum: quantum)
    }

    func frame(at time: Double, grid: MetalGlassSegmentedLens.FrameGrid?) -> CGRect {
        CGRect(x: value(x, at: time, grid: grid), y: value(y, at: time, grid: grid),
               width: max(0, value(width, at: time, grid: grid)), height: max(0, value(height, at: time, grid: grid)))
    }

    func progress(at time: Double, grid: MetalGlassSegmentedLens.FrameGrid?) -> Double {
        min(1, max(0, value(progress, at: time, grid: grid)))
    }

    private func value(_ spring: MetalGlassSpringValue, at time: Double, grid: MetalGlassSegmentedLens.FrameGrid?) -> Double {
        spring.value(at: time, steps: spring.quantum > 0 ? grid?.linkSteps(from: spring.startTime, to: time, rate: 300) : nil)
    }

    func isSettled(at time: Double) -> Bool {
        queued.isEmpty && [x, y, width, height, progress].allSatisfy { $0.isSettled(at: time) }
    }

    mutating func remove() {
        queued = []
        isPlaced = false
    }
}
