@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class MediaDustTests: ScreenTestCase {
    func testDustMovesWithoutThePageAndGoesOnFromTheSamePictureWhenTheWindowIsActiveAgain() throws {
        let views = ["true", "false"].map { "Rect().frame(width: 120, height: 80).particles(style: \"spoiler\", stationary: \($0), revealed: false)" }
        for view in views + ["Text { Span(\"Hidden words\").spoiler() }.font(24)"] {
            let stage = try PaintStage(view), empty = try PaintStage("Rect()"), before = try PaintStage(view).shot(1, 1.5)
            XCTAssertNotEqual(try stage.shot(1), before, view)
            XCTAssertNil(stage.painter.wake, "\(view) moves without the page")
            let step = try stage.nativePageStep()
            XCTAssertEqual(try paintedData(stage.size) { _ in _ = (empty.frame(1), XCTAssertEqual(step(0.5), Dust.frame)) }, before, view)
            stage.painter.keyWindow = { false }
            stage.painter.isActive = { false }
            XCTAssertNil(stage.frame(2), view)
            XCTAssertEqual(try stage.shot(4), before, view)
            stage.painter.isActive = { true }
            XCTAssertEqual(try stage.shot(10), before, view)
            XCTAssertNotEqual(try stage.shot(10.25), before, view)
        }
    }
}
