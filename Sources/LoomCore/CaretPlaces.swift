import CLoomBridge
import Foundation
import LoomBridge

extension LoomCaretLetter {
    public init(range: Range<Int>, leading: CGFloat, trailing: CGFloat, isRightToLeft: Bool) {
        self.init(start: range.lowerBound, end: range.upperBound, leading: leading, trailing: trailing, rtl: isRightToLeft ? 1 : 0)
    }
    public var range: Range<Int> { start..<end }
    public var isRightToLeft: Bool { rtl != 0 }
}

public struct LoomCaretPlaces {
    public typealias Letter = LoomCaretLetter

    public struct Place: Equatable {
        public let index: Int
        public let x: CGFloat
        fileprivate init(_ p: LoomCaretLocation) { (index, x) = (p.index, p.x) }
    }

    private let line: LoomBridgeObject?
    public let places: [Place]
    public let stops: [Place]

    public init(_ all: [Letter], isRightToLeft: Bool, isContinued: Bool = false) {
        var slots = [LoomCaretLocation](repeating: .init(), count: all.count + 1)
        let result = loom_caret_line(all, all.count, isRightToLeft, isContinued, &slots, slots.count)
        line = try? LoomBridgeObject(result)
        places = slots.prefix(result.length).map(Place.init)
        stops = isContinued ? places.filter { $0.index != all.last?.end } : places
    }

    public func place(of index: Int) -> Place? {
        guard let p = line?.use({ loom_caret_place($0, index) }), p.index >= 0 else { return nil }
        return Place(p)
    }

    public func stop(besides index: Int?, x: CGFloat, right: Bool) -> Place? {
        guard let p = line?.use({ loom_caret_stop($0, index ?? -1, x, right) }), p.index >= 0 else { return nil }
        return Place(p)
    }
}
