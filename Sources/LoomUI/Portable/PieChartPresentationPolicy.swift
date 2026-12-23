import Foundation
import LoomCore

struct PieChartTickPolicy {
    enum HoverAction { case none, rehover, repositionTooltip }

    let countsChanged: Bool
    let changed: Bool
    let done: Bool

    init(countsChanged: Bool, isCounting: Bool, frame: Int, shownHoverFrame: Int, hoverFrameCount: Int) {
        self.countsChanged = countsChanged
        changed = countsChanged || frame != shownHoverFrame
        done = !isCounting && frame >= hoverFrameCount - 1
    }

    func shouldLayout(isOnScreen: @autoclosure () -> Bool) -> Bool {
        changed && (done || isOnScreen())
    }

    func hoverAction(hasHoverPoint: Bool, idChanged: @autoclosure () -> Bool) -> HoverAction {
        guard countsChanged && hasHoverPoint else { return .none }
        return idChanged() ? .rehover : .repositionTooltip
    }

    static func shouldStopTicking(isDone: Bool, shownHoverFrame: Int, hoverFrameCount: Int) -> Bool {
        isDone && shownHoverFrame >= hoverFrameCount - 1
    }
}

enum PieChartHoverPresentationPolicy {
    static func shouldFinishImmediatelyOnRetarget(frameCount: Int, isOnScreen: @autoclosure () -> Bool) -> Bool {
        shouldStartTickingOnRetarget(frameCount: frameCount) && !isOnScreen()
    }

    static func shouldStartTickingOnRetarget(frameCount: Int) -> Bool { frameCount > 1 }

    static func shouldRelayoutOnHoverChange(idChanged: Bool, isTicking: Bool) -> Bool {
        idChanged && !isTicking
    }

    static func staleSectionIDs(existing: some Sequence<String>, active: [String]) -> [String] {
        let valid = Set(active)
        return existing.filter { !valid.contains($0) }
    }

    struct HoverState: Equatable {
        var selection: [String: CGFloat] = [:]
        var radius: [String: CGFloat] = [:]
    }

    static func projectHoverFrames(ids: [String], selection: [Double], radius: [Double], count: Int) -> [HoverState] {
        (0..<count).map { k in
            var state = HoverState()
            for (i, id) in ids.enumerated() {
                let index = k * ids.count + i
                if selection[index] > 0 { state.selection[id] = CGFloat(selection[index]) }
                if radius[index] > 0 { state.radius[id] = CGFloat(radius[index]) }
            }
            return state
        }
    }
}

struct PieChartParticleKeyframes {
    let initial: (position: CGPoint, alpha: Float, scale: CGFloat)
    private(set) var positions: [CGPoint] = []
    private(set) var positionTimes: [Double] = []
    private(set) var alphas: [Float] = []
    private(set) var scales: [CGFloat] = []
    private(set) var discreteTimes: [Double] = []
    let duration: Double

    init?(_ track: PieChartParticles.Track) {
        guard let first = track.cycle.first else { return nil }
        initial = (track.point(first.start), first.alpha, first.scale)
        duration = track.total
        _ = track.frames { life, start, end, from, to in
            positions += [start, end]
            positionTimes += [from, to]
            alphas.append(life.alpha)
            scales.append(life.scale)
            discreteTimes.append(from)
        }
        discreteTimes.append(1)
    }
}
