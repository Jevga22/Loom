import CLoomBridge
import Foundation
import LoomCore
import LoomLayoutPlans
import LoomNavigation

public enum ContainerLayout {
    static let document: Document = LoomPlans.chrome
    private static let planner = LoomTokenPlan(document)
    public static var onInstallTokens: (([String: Int]) -> Void)?

    static func adopt(_ tokens: [String: Int]) {
        planner.install(tokens)
        onInstallTokens?(tokens)
    }

    public static func metric(_ name: String) -> CGFloat { planner.metrics.dimension(name) }

    public static func curve(_ field: String) -> LoomStageCurve {
        let name = planner.metrics.layoutName(field)
        return name == "easeInOut" ? .easeInEaseOut : LoomStageCurve(rawValue: name)
    }

    static func back(_ style: ViewControllerStyle, animated: Bool, empty: Bool = false, always: Bool = false, forced: Bool = false) -> ViewControllerStyle {
        loom_nav_back(animated, empty, always, forced) ? style : .none
    }

    public static func controller(_ frame: CGRect, bar: CGFloat, leading: CGFloat = 0) -> CGRect {
        evaluate("controller", [.double(frame.minX), .double(frame.minY), .double(frame.width), .double(frame.height),
                                .double(bar), .double(leading)]).frame("rect")
    }

    public static func evaluate(_ name: String, _ arguments: [Value]) -> LoomRecord { planner.evaluate(name, arguments) }
}
