import LoomCore
import XCTest

final class VectorStepsTests: XCTestCase {
    private struct Step: Equatable {
        let verb: VectorVerb
        let scalars: [Double]
    }

    private func content(_ verbs: [VectorVerb], points: Int) -> VectorContent {
        var content = VectorContent()
        content.verbs = verbs.map(\.rawValue)
        content.points = (0..<points * 2).map(Float.init)
        return content
    }

    private func node(verbs: Range<Int32>, points: Int32) -> VectorNode {
        var node = VectorNode()
        node.verbStart = verbs.lowerBound
        node.verbCount = Int32(verbs.count)
        node.pointStart = points
        return node
    }

    private func steps(_ content: VectorContent, _ node: VectorNode) -> [Step] {
        var found: [Step] = []
        content.steps(node) { verb, points in found.append(Step(verb: verb, scalars: points.flatMap { [$0.x, $0.y] })) }
        return found
    }

    func testEveryVerbTakesItsOwnPoints() {
        let drawing = content([.move, .line, .quad, .cubic, .close, .line], points: 8)
        XCTAssertEqual(steps(drawing, node(verbs: 0..<6, points: 0)), [
            Step(verb: .move, scalars: [0, 1]),
            Step(verb: .line, scalars: [2, 3]),
            Step(verb: .quad, scalars: [4, 5, 6, 7]),
            Step(verb: .cubic, scalars: [8, 9, 10, 11, 12, 13]),
            Step(verb: .close, scalars: []),
            Step(verb: .line, scalars: [14, 15]),
        ])
    }

    func testAShapeReadsOnlyItsPartOfTheDrawing() {
        let drawing = content([.move, .line, .move, .line, .close, .move], points: 5)
        XCTAssertEqual(steps(drawing, node(verbs: 2..<5, points: 4)), [
            Step(verb: .move, scalars: [4, 5]),
            Step(verb: .line, scalars: [6, 7]),
            Step(verb: .close, scalars: []),
        ])
        XCTAssertEqual(steps(drawing, node(verbs: 3..<3, points: 4)), [])
    }

    func testADamagedShapeEndsBeforeTheFirstBadStep() {
        let short = content([.move, .cubic, .close], points: 3)
        XCTAssertEqual(steps(short, node(verbs: 0..<3, points: 0)), [Step(verb: .move, scalars: [0, 1])])
        let whole = content([.move, .close], points: 1)
        XCTAssertEqual(steps(whole, node(verbs: 0..<4, points: 0)).map(\.verb), [.move, .close])
        var unknown = content([.move, .line, .line], points: 3)
        unknown.verbs[1] = 9
        XCTAssertEqual(steps(unknown, node(verbs: 0..<3, points: 0)).map(\.verb), [.move])
    }

    func testPointsCountFromTheStartOfTheirStep() {
        let points = VectorStepPoints(scalars: ([9, 9, 1, 2, 3, 4] as [Float])[2...])
        XCTAssertEqual(points.count, 2)
        XCTAssertEqual(points[0].x, 1)
        XCTAssertEqual(points[1].y, 4)
        XCTAssertEqual(points.last?.x, 3)
        XCTAssertNil(VectorStepPoints(scalars: []).last)
    }
}
