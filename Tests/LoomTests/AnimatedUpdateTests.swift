import LoomCompiler
import LoomCore
import XCTest

final class AnimatedUpdateTests: XCTestCase {
    private func open(_ handlers: String) throws -> LoomRuntime {
        let runtime = LoomRuntime(document: try LoomCompiler.compile("state open = false\nstate rows = 1\n\(handlers)\nText(\"\\(open) \\(rows)\")"))
        _ = runtime.flush()
        return runtime
    }

    func testABlockThatChangesNothingDoesNotAnimateTheNextUpdate() throws {
        let runtime = try open("on close() { withAnimation(0.3) { open = false } }")
        runtime.handle("close")
        XCTAssertFalse(runtime.hasPendingChanges)
        runtime.set("rows", .int(2))
        XCTAssertEqual(runtime.flush().animation, 0)
    }

    func testOtherChangesOfAnActionDoNotTakeTheAnimationOfAnIdleBlock() throws {
        let runtime = try open("on scroll(y) { rows = y; withAnimation(0.3) { open = y > 40 } }")
        runtime.handle("scroll", [.int(10)])
        XCTAssertEqual(runtime.flush().animation, 0)
        runtime.handle("scroll", [.int(50)])
        XCTAssertEqual(runtime.flush().animation, 0.3)
        runtime.handle("scroll", [.int(60)])
        XCTAssertEqual(runtime.flush().animation, 0)
    }

    func testAnIdleBlockKeepsTheAnimationOfAnEarlierOne() throws {
        let runtime = try open("on both() { withAnimation(0.2) { rows += 1 }; withAnimation(0.5) { open = false } }")
        runtime.handle("both")
        XCTAssertEqual(runtime.flush().animation, 0.2)
    }

    func testAnUnchangedValueFromTheHostDoesNotAnimateTheNextUpdate() throws {
        let runtime = try open("")
        runtime.set("open", .bool(false), animation: 0.3)
        runtime.set("rows", .int(2))
        XCTAssertEqual(runtime.flush().animation, 0)
        runtime.set("open", .bool(true), animation: 0.3)
        XCTAssertEqual(runtime.flush().animation, 0.3)
    }

    func testAnEventInsideABlockAnimatesTheAnswerOfTheHost() throws {
        let runtime = try open("on ask() { withAnimation(0.3) { emit(\"load\") } }")
        runtime.handle("ask")
        runtime.set("rows", .int(2))
        XCTAssertEqual(runtime.flush().animation, 0.3)
    }
}
