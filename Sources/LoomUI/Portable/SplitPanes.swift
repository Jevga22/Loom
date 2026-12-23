import Foundation
import LoomCore
import LoomLayoutPlans

public struct LoomSplitProportion: Equatable {
    public var min: CGFloat
    public var max: CGFloat

    public init(min: CGFloat, max: CGFloat) {
        self.min = min
        self.max = max
    }

    var accepts: Bool { min != 0 || max != 0 }
}

struct LoomSplitModes {
    private var dual: LoomSplitProportion?
    private var triple: LoomSplitProportion?

    mutating func set(_ proportion: LoomSplitProportion, for state: LoomSplitState) {
        switch state {
        case .dual: dual = proportion
        case .triple: triple = proportion
        default: break
        }
    }

    func next(width: CGFloat, state: LoomSplitState, canChange: Bool, collapses: Bool, single: Bool,
              planner: LoomLayoutPlan) -> (state: LoomSplitState, collapsedByWidth: Bool?) {
        var range = Value.null
        if let dual, dual.accepts { range = .list([.double(Double(dual.min)), .double(Double(dual.max))]) }
        let plan = planner.evaluate("mode", [.double(Double(width)), .int(state.rawValue), .bool(canChange), .bool(collapses),
                                             .bool(single), range, .bool(triple?.accepts == true)])
        let next = plan["mode"]?.asInt.flatMap(LoomSplitState.init(rawValue:))
        return (next ?? state, plan["auto"].flatMap { $0.isNull ? nil : $0.isTruthy })
    }
}

struct LoomSplitPaneSize {
    let proportion: LoomSplitProportion
    let isFixed: Bool
    let collapsedWidth: CGFloat?

    var isAccessory: Bool { collapsedWidth != nil }

    func width(collapsed: Bool) -> CGFloat {
        collapsed ? collapsedWidth ?? proportion.min : proportion.min
    }

    func value(insets: Insets) -> Value {
        .record(["min": .double(Double(proportion.min)), "flex": .bool(proportion.max == .greatestFiniteMagnitude), "accessory": .bool(isAccessory),
                 "t": .double(Double(insets.top)), "b": .double(Double(insets.bottom)),
                 "l": .double(Double(insets.leading)), "r": .double(Double(insets.trailing))])
    }
}

struct LoomSplitPanes {
    let panes: [LoomSplitPaneSize?]

    static func planner(tokens: [String: Int] = [:]) -> LoomLayoutPlan {
        LoomLayoutPlan(document: LoomPlans.split, tokens: .record(tokens.mapValues(Value.int)), reusesResults: true)
    }

    var fixedCount: Int { panes.filter { $0?.isFixed == true }.count }
    var accessory: Int? { panes.firstIndex { $0?.isAccessory == true } }
    var sidebar: Int? { panes.dropLast().firstIndex { $0?.isFixed == false } }

    func fixedWidth(collapsed: Bool) -> CGFloat {
        panes.reduce(0) { sum, pane in
            guard let pane, pane.isFixed else { return sum }
            return sum + pane.width(collapsed: collapsed)
        }
    }

    func accessoryWidth(collapsed: Bool) -> CGFloat {
        accessory.flatMap { panes[$0]?.width(collapsed: collapsed) } ?? 0
    }
}

struct LoomSplitColumns {
    let frames: [CGRect]
    let handle: CGRect
    let leading: CGFloat
    let end: CGFloat
    let available: CGFloat
    let occupied: CGFloat

    init?(_ panes: LoomSplitPanes, insets: [Insets], size: CGSize, collapsed: Bool, resizes: Bool, sidebarOnRight: Bool, accessoryOnRight: Bool,
          planner: LoomLayoutPlan) {
        let facts = zip(panes.panes, insets).map { $0?.value(insets: $1) ?? .null }
        let accessory = panes.accessory
        let width = accessory == nil ? Value.null : .double(Double(panes.accessoryWidth(collapsed: collapsed)))
        let sidebar = resizes ? panes.sidebar : nil
        let plan = planner.evaluate("columns", [.double(Double(size.width)), .double(Double(size.height)), .list(facts), sidebar.map(Value.int) ?? .null,
                                                .bool(sidebarOnRight), width, .bool(accessoryOnRight), .bool(collapsed)])
        guard let rects = plan["frames"]?.asList, rects.count == panes.panes.count else { return nil }
        var frames = rects.map { LoomRecord(["rect": $0]).frame("rect") }
        if let accessory {
            let i = insets[accessory]
            let placed = planner.evaluate("accessory", [plan["ax"]!, plan["accessoryWidth"]!, .double(Double(size.height)), .double(Double(i.leading)),
                                                        .double(Double(i.top)), .double(Double(i.trailing)), .double(Double(i.bottom))])
            frames[accessory] = placed.frame("rect")
        }
        self.frames = frames
        handle = plan.frame("handle")
        leading = plan.dimension("x")
        end = plan.dimension("end")
        available = plan.dimension("available")
        occupied = plan.dimension("occupied")
    }
}
