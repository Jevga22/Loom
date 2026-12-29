import Foundation
import LoomCore

public enum LoomDocumentModalCarrier: String, Equatable, CaseIterable {
    case chrome
    case box
    case content
    case flight

    public var motionID: String { LoomDocumentModalViewPlan.motionKey(for: rawValue) }
}

public enum LoomDocumentModalMotionPlan {
    public static func doneCarrier(from movesValue: Value?) -> String? {
        guard case let .record(moves)? = movesValue else { return nil }
        return moves["done"]?.asString
    }

    public static func run(
        carriers: [LoomDocumentModalCarrier],
        movesValue: Value?,
        completion: (() -> Void)?,
        apply: (LoomDocumentModalCarrier, String, (() -> Void)?) -> Bool
    ) {
        let done = doneCarrier(from: movesValue)
        var pending = completion
        for carrier in carriers {
            let ends = carrier.rawValue == done
            if apply(carrier, carrier.motionID, ends ? pending : nil), ends { pending = nil }
        }
        pending?()
    }
}
