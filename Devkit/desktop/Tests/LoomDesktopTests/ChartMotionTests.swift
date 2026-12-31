@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class ChartMotionTests: ScreenTestCase {
    typealias Plot = (isMoving: Bool, isPie: Bool, area: CGRect, target: ClosedRange<Double>, range: ClosedRange<Double>, left: ClosedRange<Double>, right: ClosedRange<Double>?, weights: [Double], piePop: [Double], leftTicks: [String], rightTicks: [String], paths: [[Double]], angles: [Double], tooltip: CGRect?)

    static func shown(_ screen: Screen) throws -> Plot {
        var r = try XCTUnwrap(screen.hostedPage?.observe([.string("chart"), .int(0)]))
        func range() throws -> ClosedRange<Double> { try XCTUnwrap(r.double())...XCTUnwrap(r.double()) }
        func numbers() throws -> [Double] { try XCTUnwrap(r.items { $0.double() }) }
        let moves = try XCTUnwrap(r.byte()), pie = try XCTUnwrap(r.byte()), area = try XCTUnwrap(r.rect())
        let target = try range(), shown = try range(), left = try range(), right = try XCTUnwrap(r.byte()) == 1 ? try range() : nil
        let weights = try numbers(), pops = try numbers(), ticks = try XCTUnwrap(r.items { $0.text() }), other = try XCTUnwrap(r.items { $0.text() })
        let paths = try (0..<XCTUnwrap(r.count())).map { _ in try numbers() }
        return try (moves != 0, pie != 0, area, target, shown, left, right, weights, pops, ticks, other, paths, numbers(), r.rect())
    }
}
