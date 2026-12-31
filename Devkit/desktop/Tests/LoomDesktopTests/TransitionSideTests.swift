@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class TransitionSideTests: XCTestCase {
    private final class Stage: PaintStage {
        init(_ body: String, on: Bool = true) throws {
            try super.init("state on = \(on)\nZStack(alignment: .topLeading) {\n\(body)\n}.fillWidth().fillHeight()",
                           CGSize(width: 100, height: 100), paper: Ink(1, 1, 1), follows: true)
        }

        func paint(_ time: Double) {
            _ = frame(time)
        }

        func draw(_ time: Double, on: Bool? = nil) {
            if let on { session.runtime.set("on", .bool(on)) }
            paint(time)
        }

        override func find(_ id: String) -> Element? {
            var found: Element?
            session.layout(in: size).forEachDescendant { if $0.style.id == id { found = $0 } }
            return found
        }
    }

    private func picture(_ stage: Stage, at time: Double) throws -> Data { try paintedData(CGSize(width: 100, height: 100)) { _ in stage.paint(time) } }

    private func enter(_ stage: Stage, at time: Double) throws {
        stage.draw(time - 1)
        stage.draw(time, on: true)
        _ = try XCTUnwrap(stage.find("a"))
    }

    private func leave(_ stage: Stage, at time: Double) throws {
        stage.draw(time - 1)
        _ = try XCTUnwrap(stage.find("a"))
        stage.draw(time, on: false)
    }

    func testABlurredSideShowsThePictureOfAStillBlur() throws {
        func rect(_ modifiers: String, on: Bool = true) throws -> Stage {
            try Stage("if on { Rect().fill(\"#ff0000\").frame(width: 40, height: 40).padding(leading: 30, top: 30)\(modifiers).id(\"a\") }", on: on)
        }
        let soft = try picture(rect(".blur(4).opacity(0.5)"), at: 0)
        XCTAssertNotEqual(soft, try picture(rect(".opacity(0.5)"), at: 0))
        let side = "fade/1/linear+blur8|fade/1/linear+blur8"
        let entering = try rect(".transition(\"\(side)\")", on: false), leaving = try rect(".transition(\"\(side)\")")
        try enter(entering, at: 1)
        XCTAssertEqual(try picture(entering, at: 1.5), soft)
        try leave(leaving, at: 1)
        XCTAssertEqual(try picture(leaving, at: 1.5), soft)
    }

    func testALiftedViewShowsThePictureOfAStillViewOverItsBlock() throws {
        func rect(_ color: String, _ side: Int, _ modifiers: String = "") -> String { "Rect().fill(\"\(color)\").frame(width: \(side), height: \(side))\(modifiers)" }
        let place = ".padding(leading: 30, top: 30)"
        let moving = try Stage("""
        if on {
            ZStack(alignment: .topLeading) {
                \(rect("#ff0000", 40, place + ".transition(\"|fade/1/linear+blur8+lift\")"))
                \(rect("#00ff00", 60))
            }.transition("|fade/1/linear").id("a")
        }
        \(rect("#0000ff", 50))
        """)
        let still = try Stage("""
        ZStack(alignment: .topLeading) { \(rect("#00ff00", 60)) }.opacity(0.5)
        \(rect("#0000ff", 50))
        \(rect("#ff0000", 40, place + ".blur(4).opacity(0.5)"))
        """)
        try leave(moving, at: 1)
        XCTAssertEqual(try picture(moving, at: 1.5), try picture(still, at: 0))
    }
}
