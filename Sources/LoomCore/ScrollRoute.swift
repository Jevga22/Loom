import Foundation

public struct LoomScrollRoute {
    public struct Delivery {
        public let element: Element
        public let phase: String
        public let momentum: String
    }

    public enum Outcome {
        case passes
        case swallowed
        case delivers(Delivery)
    }

    public private(set) weak var target: Element?
    public private(set) var isResolved = false
    package private(set) var claimsMomentum = false
    private weak var momentumTarget: Element?

    public init() {}

    public mutating func route(phase: LoomEventPhase, momentum: LoomEventPhase, find: () -> Element?) -> Outcome {
        if !momentum.isEmpty {
            guard claimsMomentum else { return .passes }
            let element = momentumTarget
            if momentum == .ended || momentum == .cancelled { (claimsMomentum, momentumTarget) = (false, nil) }
            return element.map { .delivers(Delivery(element: $0, phase: "", momentum: Self.name(momentum))) } ?? .swallowed
        }
        if phase.isEmpty { return Self.delivery(find(), phase: "") }
        if phase == .mayBegin { return .passes }
        let ends = phase == .ended || phase == .cancelled
        if !ends, phase == .began || !isResolved {
            (isResolved, claimsMomentum, momentumTarget) = (true, false, nil)
            target = find()
        }
        let element = target
        if ends {
            (isResolved, target) = (false, nil)
            claimsMomentum = phase == .ended && element != nil
            momentumTarget = claimsMomentum ? element : nil
        }
        return Self.delivery(element, phase: Self.name(phase))
    }

    public mutating func cancel() -> Element? {
        defer { self = LoomScrollRoute() }
        return target
    }

    public static func arguments(for e: Element, dx: Double, dy: Double, at local: CGPoint, phase: String, momentum: String = "", time: Double, precise: Bool, modifiers: Value, inverted: Bool = false) -> [Value] {
        [.double(e.rightToLeft ? -dx : dx), .double(dy), .string(phase), .bool(!momentum.isEmpty), .double(Double(local.x)), .double(Double(local.y)),
         .double(time), .bool(precise), modifiers, .bool(inverted), .string(momentum)]
    }

    private static func delivery(_ element: Element?, phase: String) -> Outcome {
        element.map { .delivers(Delivery(element: $0, phase: phase, momentum: "")) } ?? .passes
    }

    private static func name(_ phase: LoomEventPhase) -> String {
        phase == .began ? "began" : phase == .ended ? "ended" : phase == .cancelled ? "cancelled" : "changed"
    }
}
