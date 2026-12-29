import Foundation
import LoomCore
@testable import LoomNavigation
import XCTest

final class ScreenNavigationTests: XCTestCase {
    private final class Item {}

    func testATurnLocksUntilItsScreenArrives() {
        let root = Item(), chat = Item()
        let navigation = LoomNavigationController(root: root)
        XCTAssertNil(navigation.previous)
        navigation.insert(chat, at: 1)
        XCTAssertTrue(navigation.previous === root)
        XCTAssertTrue(navigation.displayed === root)
        let turn = navigation.begin(chat)
        XCTAssertTrue(navigation.locked)
        XCTAssertFalse(navigation.status(turn).left)
        XCTAssertFalse(navigation.status(turn).current)
        navigation.show(turn)
        XCTAssertTrue(navigation.displayed === chat)
        XCTAssertTrue(navigation.status(turn).left)
        XCTAssertTrue(navigation.status(turn).current)
        navigation.unlock(after: turn)
        XCTAssertFalse(navigation.locked)
    }

    func testAnOlderTurnNeitherArrivesNorUnlocks() {
        let root = Item(), chat = Item(), profile = Item()
        let navigation = LoomNavigationController(root: root)
        let first = navigation.begin(chat)
        navigation.show(first)
        let second = navigation.begin(profile)
        XCTAssertFalse(navigation.status(first).current)
        navigation.unlock(after: first)
        XCTAssertTrue(navigation.locked)
        navigation.show(second)
        XCTAssertTrue(navigation.status(second).current)
        let back = navigation.begin(chat)
        navigation.show(back)
        XCTAssertFalse(navigation.status(first).current)
        XCTAssertTrue(navigation.status(back).current)
    }

    func testAReturnToTheSameScreenHasNotLeftIt() {
        let root = Item()
        let navigation = LoomNavigationController(root: root)
        let turn = navigation.begin(root)
        navigation.show(turn)
        XCTAssertFalse(navigation.status(turn).left)
        XCTAssertTrue(navigation.status(turn).current)
    }

    private final class Window: LoomHostWindow {
        var frame = CGRect.zero, windowNumber = 1, backingScaleFactor: CGFloat = 1, isKeyWindow = true, focusTarget: LoomFocusTarget?
        func convertPoint(toScreen point: CGPoint) -> CGPoint { point }
        func convertPoint(fromScreen point: CGPoint) -> CGPoint { point }
        func makeKeyAndOrderFront(_ sender: Any?) {}
    }

    private final class Host: LoomFocusHost {
        var frame = CGRect.zero, bounds = CGRect.zero, isHidden = false, childHosts: [LoomHost] = []
        weak var frameWindow: LoomHostWindow?
        private weak var parent: Host?
        var isHiddenOrHasHiddenAncestor: Bool { isHidden || parent?.isHiddenOrHasHiddenAncestor == true }

        init(in parent: Host? = nil, window: Window) { (self.parent, frameWindow) = (parent, window) }

        func removeFromSuperview() {}
        func isInside(_ host: LoomHost) -> Bool { host === self || parent?.isInside(host) == true }
    }

    private final class Input: LoomFocusProxy {
        weak var focusHost: LoomFocusHost?
        var resolvedFocus: LoomFocusTarget? { focusHost == nil ? nil : self }

        init(_ host: Host) { focusHost = host }
    }

    func testAScreenGetsItsFocusBackOnce() {
        let chat = Item(), profile = Item(), window = Window(), page = Host(window: window), field = Host(in: page, window: window)
        var focus = ScreenFocus()
        focus.remember(LoomFocusReturn(nil, host: nil), for: chat, page: page)
        focus.remember(LoomFocusReturn(page, host: page), for: chat, page: page)
        focus.remember(LoomFocusReturn(field, host: field), for: chat, page: Host(window: window))
        XCTAssertEqual(focus.count, 0)
        focus.remember(LoomFocusReturn(field, host: field), for: chat, page: page)
        XCTAssertNil(focus.take(for: profile, page: page, in: window))
        XCTAssertTrue(focus.take(for: chat, page: page, in: window) === field)
        XCTAssertNil(focus.take(for: chat, page: page, in: window))
    }

    func testAFocusThatCannotReturnIsForgotten() {
        let chat = Item(), window = Window(), page = Host(window: window), field = Host(in: page, window: window)
        var focus = ScreenFocus()
        focus.remember(LoomFocusReturn(field, host: field), for: chat, page: page)
        XCTAssertNil(focus.take(for: chat, page: page, in: Window()))
        XCTAssertEqual(focus.count, 0)
        focus.remember(LoomFocusReturn(field, host: field), for: chat, page: page)
        page.isHidden = true
        XCTAssertNil(focus.take(for: chat, page: page, in: window))
        page.isHidden = false
        focus.remember(LoomFocusReturn(field, host: field), for: chat, page: page)
        focus.forget(chat)
        XCTAssertNil(focus.take(for: chat, page: page, in: window))
    }

    func testARememberedViewIsNotKeptAlive() {
        let chat = Item(), window = Window(), page = Host(window: window)
        var focus = ScreenFocus()
        weak var gone: Host?
        do {
            let field = Host(in: page, window: window)
            gone = field
            focus.remember(LoomFocusReturn(field, host: field), for: chat, page: page)
        }
        XCTAssertNil(gone)
        XCTAssertNil(focus.take(for: chat, page: page, in: window))
    }

    func testAFieldOfADocumentIsRememberedByItself() {
        let chat = Item(), window = Window(), page = Host(window: window), document = Host(in: page, window: window)
        var focus = ScreenFocus()
        weak var field: Input?
        do {
            let input = Input(document)
            field = input
            focus.remember(LoomFocusReturn(input, host: nil), for: chat, page: page)
        }
        XCTAssertNotNil(field)
        XCTAssertTrue(focus.take(for: chat, page: page, in: window) === field)
        XCTAssertNil(field)
    }
}
