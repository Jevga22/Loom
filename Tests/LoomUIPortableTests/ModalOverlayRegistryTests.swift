import XCTest
@testable import LoomUI

final class ModalOverlayRegistryTests: XCTestCase {
    private final class Window {
        weak var parent: Window?
        var visible = true
    }

    private final class Overlay: ModalOverlayHost {
        let window: Window
        weak var mainWindow: Window?
        weak var sourceWindow: Window?
        let hostedPresentation: AnyObject?

        init(window: Window = Window(), main: Window? = nil, source: Window? = nil, host: AnyObject? = nil) {
            self.window = window
            mainWindow = main
            sourceWindow = source
            hostedPresentation = host
        }
    }

    private let registry = ModalOverlayRegistry<Overlay>()

    private func resolve(_ window: Window, key: Window? = nil) -> Overlay? {
        registry.resolve(for: window, keyWindow: { key }, parent: { $0.parent }, isVisible: { $0.visible }) {
            Overlay(main: $0, source: $1)
        }
    }

    func testOverlayAndChildTakePriorityOverKeyWindow() throws {
        let main = Window(), child = Window()
        child.parent = main
        let first = try XCTUnwrap(registry.resolve(for: child, keyWindow: {
            XCTFail("A child already identifies its main window")
            return nil
        }, parent: { $0.parent }, isVisible: { $0.visible }) { Overlay(main: $0, source: $1) })
        XCTAssertTrue(first.mainWindow === main)
        XCTAssertTrue(first.sourceWindow === child)
        child.visible = false
        XCTAssertTrue(resolve(child) === first)
        XCTAssertTrue(resolve(main) === first)
        let direct = registry.resolve(for: first.window, keyWindow: { nil }, parent: { _ in
            XCTFail("The requested window already hosts the overlay")
            return nil
        }, isVisible: { _ in false }) { Overlay(main: $0, source: $1) }
        XCTAssertTrue(direct === first)
    }

    func testOnlyAVisibleKeyChildCanStartAnOverlayFromMain() throws {
        let main = Window(), key = Window(), other = Window()
        XCTAssertNil(resolve(main))
        key.parent = other
        XCTAssertNil(resolve(main, key: key))
        key.parent = main
        key.visible = false
        XCTAssertNil(resolve(main, key: key))
        key.visible = true
        let active = try XCTUnwrap(resolve(main, key: key))
        XCTAssertTrue(active.mainWindow === main)
        XCTAssertTrue(active.sourceWindow === key)
        XCTAssertTrue(resolve(key) === active)
        XCTAssertTrue(resolve(main, key: other) === active)
    }

    func testFirstOverlayForMainDeterminesReuseWhenTheSourceChanges() throws {
        let main = Window(), a = Window(), b = Window()
        a.parent = main
        b.parent = main
        let first = try XCTUnwrap(resolve(a))
        let second = try XCTUnwrap(resolve(b))
        XCTAssertFalse(first === second)
        XCTAssertTrue(second.sourceWindow === b)
        XCTAssertTrue(resolve(main) === first)
        b.visible = false
        XCTAssertNil(resolve(main, key: b))
        XCTAssertTrue(resolve(second.window) === second)
        XCTAssertTrue(resolve(main) === first)
    }

    func testEachChildWindowReusesItsOwnOverlay() throws {
        let main = Window(), a = Window(), b = Window()
        a.parent = main
        b.parent = main
        let first = try XCTUnwrap(resolve(a))
        let second = try XCTUnwrap(resolve(b))
        XCTAssertTrue(resolve(b) === second)
        XCTAssertTrue(resolve(main, key: b) === second)
        XCTAssertTrue(resolve(a) === first)
    }

    func testAdoptionRequiresBothWindowAndHostAndDoesNotRetainThePresentation() {
        let window = Window(), host = Window()
        var creations = 0
        func adopt(_ window: Window, _ host: Window) -> Overlay {
            registry.adopt(window: window, host: host) {
                creations += 1
                return Overlay(window: window, host: host)
            }
        }
        weak var released: Overlay?
        do {
            let item = adopt(window, host)
            released = item
            XCTAssertTrue(adopt(window, host) === item)
            XCTAssertTrue(resolve(window) === item)
            XCTAssertFalse(adopt(Window(), host) === item)
            XCTAssertFalse(adopt(window, Window()) === item)
            XCTAssertEqual(creations, 3)
        }
        XCTAssertNil(released)
        XCTAssertNil(resolve(window))
        let replacement = adopt(window, host)
        XCTAssertTrue(resolve(window) === replacement)
        XCTAssertEqual(creations, 4)
    }
}
