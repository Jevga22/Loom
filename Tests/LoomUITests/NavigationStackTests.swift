import AppKit
import XCTest
import LoomNavigation
@testable import LoomUI

final class NavigationStackTests: XCTestCase {
    private final class Screen {}

    func testSectionsKeepSelectionByIdentity() {
        let pages = [Screen(), Screen(), Screen()]
        var stack = LoomSectionStack<Screen>()
        stack.insert(pages[0], at: 0)
        stack.insert(pages[1], at: 1)
        stack.select(1)
        stack.insert(pages[2], at: 0)
        XCTAssertEqual(stack.selectedIndex, 2)
        stack.move(from: 2, to: 1)
        XCTAssertTrue(stack.items[stack.selectedIndex] === pages[1])
        XCTAssertTrue(stack.remove(at: 1) === pages[1])
        XCTAssertTrue(stack.items[stack.selectedIndex] === pages[0])
        _ = stack.remove(at: 1)
        XCTAssertEqual(stack.selectedIndex, 0)
    }

    func testRemovingScreensAboveAMatchDisplaysTheMatch() {
        let navigation = LoomNavigationHost(LoomScreenHost(), nil)
        navigation.loadViewIfNeeded(NSRect(x: 0, y: 0, width: 800, height: 600))
        let chat = LoomScreenHost(), info = LoomScreenHost()
        for screen in [chat, info] {
            screen.readyOnce()
            navigation.push(screen, false)
        }
        XCTAssertTrue(navigation.controller === info)
        navigation.removeUntil { $0 === chat }
        XCTAssertEqual(navigation.stack.count, 2)
        XCTAssertTrue(navigation.controller === chat)
    }

    func testReplacementAndPopNeverDuplicateTheRoot() {
        let root = Screen(), chat = Screen(), settings = Screen(), child = Screen()
        let nav = LoomNavigationController(root: root)
        nav.push(chat)
        nav.push(settings)
        nav.push(child)
        nav.push(settings)
        XCTAssertTrue(nav.previous === child)
        XCTAssertEqual(nav.screens.count, 4)
        XCTAssertTrue(nav.pop() === settings)
        XCTAssertTrue(nav.replace(with: chat, above: root).first === child)
        nav.setRoot(settings)
        XCTAssertTrue(nav.previous === settings)
        XCTAssertTrue(nav.popToRoot().first === chat)
        XCTAssertNil(nav.pop())
        XCTAssertTrue(nav.screens.first === settings)
    }
}
