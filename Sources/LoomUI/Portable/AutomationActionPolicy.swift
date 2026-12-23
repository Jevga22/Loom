import Foundation

enum AutomationActionPolicy {
    enum MoveDecision: Equatable {
        case proceed
        case noChange
        case failure(String)
    }

    enum PointerPhase: Equatable {
        case press
        case drag
        case hover
        case endHover
        case release
    }

    static func moveDecision(reordering: Bool, busy: Bool, hasRow: Bool, from: Int?, range: ClosedRange<Int>?, index: Int) -> MoveDecision {
        if reordering { return .failure("a drag is in progress") }
        if busy { return .failure("it is busy") }
        guard hasRow else { return .failure("neither it nor a row around it is in a loop with .onMove { … }") }
        guard let from else { return .failure("its row is not realised; scroll(…) to it first") }
        guard let range else { return .failure("its row cannot move (.moveDisabled)") }
        guard range.contains(index) else { return .failure("index \(index) is outside \(range.lowerBound)…\(range.upperBound), where its row can move") }
        return index == from ? .noChange : .proceed
    }

    static func canSelect(isSegments: Bool, disabled: Bool, busy: Bool) -> Bool {
        isSegments && !disabled && !busy
    }

    static func pinShift(_ shifts: [CGFloat]) -> CGFloat { shifts.reduce(0, +) }

    static func canType(visible: Bool, disabled: Bool, isTextField: Bool, hasBindingOrChange: Bool) -> Bool {
        visible && !disabled && isTextField && hasBindingOrChange
    }

    static func pointerPoint(x: CGFloat, y: CGFloat, bounds: CGSize, control: CGSize) -> CGPoint {
        CGPoint(x: x + ((bounds.width - control.width) / 2).rounded(), y: y + ((bounds.height - control.height) / 2).rounded())
    }

    static func pointerPhase(_ phase: Int) -> PointerPhase {
        switch phase {
        case 0: return .press
        case 1: return .drag
        case 3: return .hover
        case 4: return .endHover
        default: return .release
        }
    }

    static func metalGlassStats(groupCount: Int, sharedCount: Int, controlCount: Int, captureSeconds: [Double], gpuSeconds: [Double], copiedLayers: [Int], passes: Int, watching: Bool, busy: Bool, idleFrames: Int) -> [String: Double] {
        ["groups": Double(groupCount), "shared": Double(sharedCount), "controls": Double(controlCount),
         "captureSeconds": captureSeconds.reduce(0, +), "gpuSeconds": gpuSeconds.reduce(0, +),
         "copiedLayers": copiedLayers.reduce(0) { $0 + Double($1) }, "passes": Double(passes),
         "watching": watching ? 1 : 0, "busy": busy ? 1 : 0, "idleFrames": Double(idleFrames)]
    }
}
