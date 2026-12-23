import Foundation
import XCTest
@testable import LoomUI

final class WindowActivityTests: XCTestCase {
    private final class Window {}

    private final class View {
        weak var window: Window?
        var changes: [Observer.Change] = []

        init(_ window: Window) { self.window = window }
    }

    private typealias Observer = LoomWindowActivityObserver<Window, View>

    private let center = NotificationCenter()
    private let key = Notification.Name("key")
    private let main = Notification.Name("main")
    private let application = Notification.Name("application")
    private let occlusion = Notification.Name("occlusion")

    private func observer() -> Observer {
        Observer(center: center, windowOfView: { $0.window },
                 changes: [key: .key, main: .main, application: .application, occlusion: .occlusion]) {
            $0.changes.append($1)
        }
    }

    func testGlassFollowsWindowChangesAndOnlyKeyAndMainNotifications() {
        let observer = observer()
        let first = Window(), second = Window()
        let view = View(first)
        XCTAssertTrue(observer.follow(first, insteadOf: nil, for: view))
        XCTAssertFalse(observer.follow(first, insteadOf: first, for: view))
        XCTAssertEqual(observer.attachedViewCount(in: first), 1)
        for name in [key, main, application, occlusion] { center.post(name: name, object: first) }
        XCTAssertEqual(view.changes.filter { $0.affectsGlass }, [.key, .main])

        view.window = second
        XCTAssertTrue(observer.follow(second, insteadOf: first, for: view))
        XCTAssertEqual(observer.attachedViewCount(in: first), 0)
        view.changes.removeAll()
        center.post(name: key, object: first)
        center.post(name: main, object: second)
        XCTAssertEqual(view.changes, [.main])

        view.window = nil
        XCTAssertTrue(observer.follow(nil, insteadOf: second, for: view))
        XCTAssertFalse(observer.follow(nil, insteadOf: nil, for: view))
        XCTAssertEqual(observer.attachedViewCount(in: second), 0)
    }

    func testWindowChangesStayLocalAndApplicationChangesReachEveryViewOnce() {
        let observer = observer()
        let first = Window(), second = Window()
        defer { withExtendedLifetime((observer, first, second)) {} }
        let a = View(first), b = View(first), c = View(second)
        observer.attach(a, to: first)
        observer.attach(a, to: first)
        observer.attach(b, to: first)
        observer.attach(c, to: second)
        XCTAssertEqual(observer.attachedViewCount(in: first), 2)

        center.post(name: key, object: first)
        center.post(name: main, object: second)
        center.post(name: occlusion, object: first)
        center.post(name: key, object: nil)
        center.post(name: main, object: a)
        center.post(name: application, object: nil)
        XCTAssertEqual(a.changes, [.key, .occlusion, .application])
        XCTAssertEqual(b.changes, a.changes)
        XCTAssertEqual(c.changes, [.main, .application])
    }

    func testMovingDetachingAndReleasingTheObserverStopOldDeliveries() {
        let first = Window(), second = Window()
        let view = View(first)
        weak var released: Observer?
        do {
            let observer = observer()
            defer { withExtendedLifetime((observer, first, second)) {} }
            released = observer
            observer.attach(view, to: first)
            view.window = second
            observer.attach(view, to: second)
            center.post(name: key, object: first)
            center.post(name: application, object: first)
            center.post(name: main, object: second)
            observer.detach(view, from: second)
            center.post(name: application, object: nil)
            center.post(name: key, object: second)
            observer.attach(view, to: second)
            center.post(name: occlusion, object: second)
        }
        XCTAssertNil(released)
        center.post(name: key, object: second)
        XCTAssertEqual(view.changes, [.application, .main, .occlusion])
    }
}
