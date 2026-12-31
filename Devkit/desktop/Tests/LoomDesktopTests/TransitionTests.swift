@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TransitionTests: ScreenTestCase {
    func testRowsRemovedBeforeDrawingAreReleased() throws {
        for animation in [0.0, 0.3] {
            try checkRemoval(animation: animation, drawn: false)
            try checkRemoval(animation: animation, drawn: true)
        }
    }

    private func checkRemoval(animation: Double, drawn: Bool) throws {
        let effect = animation == 0 ? fades : ""
        let stage = try PaintStage("state items = [] ScrollView { LazyVStack { for item in items key item { Text(item)\(effect) } } }", visibleRowsOnly: true)
        let runtime = stage.session.runtime
        if drawn { stage.frame(0) }
        runtime.set("items", .list([.string("row")]))
        _ = runtime.flush()
        let list = try XCTUnwrap(runtime.lazyForEaches.first)
        weak var row: Element?
        row = runtime.realize(list, row: 0)
        XCTAssertNotNil(row)
        _ = runtime.flush()
        runtime.animateNextFlush(animation)
        runtime.set("items", .list([]))
        stage.frame(1)
        withExtendedLifetime(stage) { XCTAssertNil(row, "drawn \(drawn), animation \(animation)") }
    }

    private final class Stage: PaintStage {
        private(set) var wake: Double?

        init(_ source: String) throws {
            try super.init(source, CGSize(width: 200, height: 200), paper: Ink(1, 1, 1), follows: true)
        }

        @discardableResult
        func draw(_ time: Double, on: Bool? = nil, animated: Double = 0) -> [Drawn] {
            session.runtime.animateNextFlush(animated)
            wake = frame(time, on.map { ["on": .bool($0)] } ?? [:])
            guard let art = screen.hostedPage?.presentedArt() else { XCTFail("Missing hosted pictures"); return [] }
            return art.map {
                Drawn(name: $0.name, alpha: ($0.opacity * 1000).rounded() / 1000, rect: $0.place.bounds(CGRect(origin: .zero, size: $0.size)))
            }
        }
    }

    private let fades = ".transition(\"fade/1/linear|fade/1/linear\")"
    private let full = CGRect(x: 0, y: 0, width: 40, height: 40)

    func testAShownViewWhoseFlagsWereClearedDoesNotEnterAgain() throws {
        for modifiers in ["", fades] {
            let stage = try Stage("state on = false\nZStack(alignment: .topLeading) { Image(\"a\").frame(width: 40, height: 40).cornerRadius(on ? 4 : 0)\(modifiers) }.fillWidth().fillHeight()")
            XCTAssertEqual(stage.draw(0), [Drawn(name: "a", alpha: 1, rect: full)])
            try XCTUnwrap(stage.session.runtime.root.children.first).dirty = []
            XCTAssertEqual(stage.draw(1, on: true, animated: 1), [Drawn(name: "a", alpha: 1, rect: full)])
            XCTAssertEqual(stage.hasTransitions, false)
        }
    }
}
