import LoomCore
import XCTest

final class PieChartStateTests: XCTestCase {
    private typealias State = PieChartState<Int, String, Int>

    private let photos = State.Model(items: [.init(id: "a", count: 50, color: 1, badge: "Photos"), .init(id: "b", count: 30, color: 2), .init(id: "c", count: 20, color: 3, badge: "Files")])

    private func update(_ state: inout State, _ time: Double, to model: State.Model? = nil, width: CGFloat = 300, at point: CGPoint? = nil, still: Bool = false) {
        let next = model ?? state.model
        state.update(model: next, size: CGSize(width: width, height: 200), pointer: point, still: still, at: time)
    }

    private func point(_ angle: CGFloat, radius: CGFloat = 65) -> CGPoint { CGPoint(x: 150 + cos(angle) * radius, y: 100 + sin(angle) * radius) }

    private func settled() -> (state: State, points: [CGPoint]) {
        var state = State()
        update(&state, 0, to: photos)
        update(&state, 4)
        return (state, state.sectors.map { point($0.middle) })
    }

    func testTheHoverEndsAtOnceWhereNobodySeesIt() {
        var (state, points) = settled()
        update(&state, 4, at: points[0])
        state.finishHover(at: 4)
        XCTAssertEqual(state.sectors.map(\.radius), [91, 86, 86])
        XCTAssertFalse(state.isMoving(at: 4))
    }

    func testAfterAClickThePieWaitsForThePointerToMove() {
        var (state, points) = settled()
        let p = points[0], hole = point(0, radius: 0)
        update(&state, 4, at: p)
        update(&state, 5, at: p)
        XCTAssertNil(state.click(at: hole))
        XCTAssertEqual(state.click(at: p), "a")
        update(&state, 5, at: p)
        XCTAssertNil(state.bubble)
        XCTAssertEqual(state.leaving?.opacity(at: 5), 1)
        XCTAssertEqual(state.hovered, "a")
        update(&state, 6, to: State.Model(items: photos.items.reversed()), at: p, still: true)
        XCTAssertEqual(state.hovered, "a", "the slice that was picked stays large")
        XCTAssertEqual(state.sectors.map(\.radius), [86, 86, 91])
        XCTAssertNil(state.bubble)
        update(&state, 7, at: CGPoint(x: p.x + 1, y: p.y), still: true)
        XCTAssertEqual(state.hovered, "b")
        update(&state, 8, at: points[2], still: true)
        XCTAssertEqual(state.click(at: points[2]), "a")
        update(&state, 9)
        XCTAssertNil(state.hovered)
    }
}
