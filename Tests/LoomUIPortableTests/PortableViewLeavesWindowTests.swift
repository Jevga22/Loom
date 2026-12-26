#if LOOM_PORTABLE
import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@testable import LoomNavigation
@_spi(LoomDesktop) @testable import LoomUI
import XCTest

final class PortableViewLeavesWindowTests: XCTestCase {
    private final class Surface: TestSurface, LoomViewSurface {
        var textSelection: LoomSurfaceSelection?
        var holdsSwipedRow = true

        func closeSwipedRow() { holdsSwipedRow = false }
    }

    override func tearDown() {
        LoomView.makeSurface = nil
        super.tearDown()
    }

    private func held() throws -> (LoomViewWindow, LoomView, Surface) {
        LoomView.makeSurface = { Surface(plain: $0) }
        let view = LoomView(document: try LoomCompiler.compile("Text(\"Hello\").id(\"text\")"), context: LoomUIContext(theme: .light, localize: { $0 }), frame: CGRect(x: 0, y: 0, width: 100, height: 100), trust: .app)
        let window = LoomViewWindow(size: CGSize(width: 100, height: 100)), surface = try XCTUnwrap(view.surface as? Surface)
        window.root.addSubview(view)
        surface.textSelection = LoomSurfaceSelection(try XCTUnwrap(view.element(id: "text")), NSRange(location: 0, length: 3))
        surface.holdsSwipedRow = true
        return (window, view, surface)
    }

    func testAViewThatLeavesItsWindowForgetsTheSelectionAndClosesTheRow() throws {
        let (window, view, surface) = try held()
        view.removeFromSuperview()
        XCTAssertNil(surface.textSelection)
        XCTAssertFalse(surface.holdsSwipedRow)
        window.root.addSubview(view)
        XCTAssertNil(surface.textSelection)
    }

    func testAHiddenViewKeepsThem() throws {
        let (_, view, surface) = try held()
        view.isHidden = true
        view.isHidden = false
        XCTAssertNotNil(surface.textSelection)
        XCTAssertTrue(surface.holdsSwipedRow)
    }

    func testAViewThatMovesToAnotherWindowKeepsThem() throws {
        let (_, view, surface) = try held(), other = LoomViewWindow(size: CGSize(width: 100, height: 100))
        view.move(to: other)
        XCTAssertNotNil(surface.textSelection)
        XCTAssertTrue(surface.holdsSwipedRow)
    }

    private func timed(keeps: Bool = false) throws -> (window: LoomPresentedWindow, view: LoomView) {
        let view = LoomView(document: try LoomCompiler.compile("""
        \(keeps ? "meta keepsTimers = true" : "")
        state ticks = 0
        on run { after(60) { ticks += 1 } every(60) { ticks += 1 } }
        Text(str(ticks))
        """), context: LoomUIContext(theme: .light, localize: { $0 }), frame: CGRect(x: 0, y: 0, width: 100, height: 100), trust: .app)
        let window = LoomPresentedWindow(size: CGSize(width: 100, height: 100))
        window.fill(with: view)
        window.isVisible = true
        XCTAssertTrue(view.runtime.handle("run", []))
        XCTAssertEqual(timers(view), 2)
        return (window, view)
    }

    private func timers(_ view: LoomView) -> Int { view.runtime.developerTimers.count }

    private func endTurn() { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }

    func testTimersEndWhenTheViewStaysOutOfAWindow() throws {
        let (window, view) = try timed()
        view.removeFromSuperview()
        XCTAssertEqual(timers(view), 2)
        endTurn()
        XCTAssertEqual(timers(view), 0)
        window.fill(with: view)
        endTurn()
        XCTAssertEqual(timers(view), 0)
        XCTAssertTrue(view.runtime.handle("run", []))
        endTurn()
        XCTAssertEqual(timers(view), 2)
    }

    func testTimersGoOnInAViewThatIsBackInTheSameTurn() throws {
        let (_, view) = try timed(), other = LoomPresentedWindow(size: CGSize(width: 100, height: 100))
        view.removeFromSuperview()
        other.fill(with: view)
        endTurn()
        XCTAssertEqual(timers(view), 2)
    }

    func testTimersEndWithTheWindowWhoeverClosesIt() throws {
        for close in [{ $0.close() }, { $0.closedBySystem() }] as [(LoomPresentedWindow) -> Void] {
            let (window, view) = try timed()
            close(window)
            XCTAssertTrue(view.window === window)
            XCTAssertEqual(timers(view), 0)
        }
    }

    func testKeptTimersOutliveTheWindow() throws {
        let (window, view) = try timed(keeps: true)
        window.close()
        view.removeFromSuperview()
        endTurn()
        XCTAssertEqual(timers(view), 2)
    }

    func testADocumentThatIsGivenAgainStartsWithoutItsOldTimers() throws {
        let (_, view) = try timed(), context = LoomUIContext(theme: .dark, localize: { $0 })
        view.update(context: context)
        XCTAssertEqual(timers(view), 2)
        view.update(context: context, document: view.runtime.document)
        XCTAssertEqual(timers(view), 0)
    }

    func testOnlyAnAppStillWaitsForAnswersOutsideAWindow() throws {
        for trust in [LoomTrust.user, .app] {
            let libraries = LoomLibraries.standard.merged(with: LoomLibraries([LoomLibrary(name: "api", summary: "", functions: [LoomFunction("fetch", [], kind: .async, access: .public, summary: "")])]))
            var cancelled = 0
            libraries.implementAsync("api.fetch") { _, call in call.onCancel { cancelled += 1 } }
            var context = LoomUIContext(theme: .light, localize: { $0 })
            context.libraries = libraries
            let view = LoomView(document: try LoomCompiler.compile("import api\non run { let answer = await api.fetch() }\nText(\"x\")", libraries: libraries, trust: trust), context: context, frame: .zero, trust: trust)
            let window = LoomPresentedWindow(size: CGSize(width: 100, height: 100))
            window.fill(with: view)
            XCTAssertTrue(view.runtime.handle("run", []))
            view.removeFromSuperview()
            XCTAssertEqual(cancelled, trust == .user ? 1 : 0)
        }
    }
}
#endif
