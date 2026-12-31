@testable import LoomRenderer
@testable import LoomCore
import LoomGeometry
import XCTest

final class RestingPaintTests: XCTestCase {
    private let source = """
    ZStack(alignment: .topLeading) {
        VStack { Rect().fill(.surface).frame(width: 40, height: 30) }.background(.text).id("first")
        VStack { Rect().fill(.accent).frame(width: 60, height: 40).id("box") }.padding(20).background(.surface).id("holder")
        Text("Resting view").id("text")
    }
    """

    func testRowMovesKnowWhenTheyAreEmpty() throws {
        let stage = try PaintStage(source), moves = stage.painter.rowMoves
        _ = stage.session.layout(in: stage.size)
        let text = try stage.element("text")
        XCTAssertTrue(moves.isEmpty)
        moves.add(text, offset: CGPoint(x: 0, y: 5), fades: false, height: nil, duration: 1, curve: "linear", at: 0)
        XCTAssertFalse(moves.isEmpty)
        moves.removeSettled(at: 0.5)
        XCTAssertFalse(moves.isEmpty)
        moves.removeSettled(at: 1)
        XCTAssertTrue(moves.isEmpty)
        moves.add(text, offset: CGPoint(x: 0, y: 5), fades: false, height: nil, duration: 1, curve: "linear", at: 1)
        moves.add(text, offset: .zero, fades: false, height: nil, duration: 1, curve: "linear", at: 1)
        XCTAssertTrue(moves.isEmpty)
    }
}
