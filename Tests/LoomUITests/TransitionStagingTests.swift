import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class TransitionStagingTests: XCTestCase {
    private func make(_ body: String) throws -> LoomView {
        let view = LoomView(document: try LoomCompiler.compile(body), frame: NSRect(x: 0, y: 0, width: 400, height: 200))
        view.trust = .app
        view.structuralAnimation = 0
        view.updateNow()
        return view
    }

    func testAnInsertedViewEntersFromItsOffsetOnItsOwnSpringWhileMovesKeepTheSpring() throws {
        let view = try make("""
        state items = [1, 2]
        HStack(spacing: 10) {
            for it in items key it {
                Rect().frame(width: 40, height: 40).fill(.blue)
                    .transition("springGrow@0.01+x-120|fade/0.2/easeOut")
                    .animation(stiffness: 1000, damping: 500, mass: 3)
                    .id("action_\\(it)")
            }
        }
        """)
        view.runtime.set("items", .list([.int(1), .int(2), .int(3)]))
        view.updateNow()
        let layer = try XCTUnwrap(view.element(id: "action_3")?.renderObject as? LoomLayer)
        let move = try XCTUnwrap(layer.animation(forKey: "appearOffset") as? CASpringAnimation)
        XCTAssertEqual(move.keyPath, "position")
        XCTAssertTrue(move.isAdditive)
        XCTAssertEqual((move.fromValue as? NSValue)?.pointValue, CGPoint(x: -120, y: 0))
        XCTAssertEqual(move.mass, 3)
        XCTAssertEqual(move.stiffness, 1000)
        XCTAssertEqual(move.damping, 500)
        XCTAssertEqual((layer.animation(forKey: "appear") as? CABasicAnimation)?.fromValue as? Double, 0.01)
    }

    private func retiringIndexAndNew(_ exit: String) throws -> (old: Int, new: Int) {
        let view = try make("""
        state tips = [0]
        ZStack {
            for t in tips key t {
                Rect().frame(width: 80, height: 20).fill(.blue).transition("fade|\(exit)").animation(0.2).id("tooltip_\\(t)")
            }
        }
        """)
        let old = try XCTUnwrap(view.element(id: "tooltip_0")?.renderObject as? LoomLayer)
        view.runtime.set("tips", .list([.int(1)]))
        view.updateNow()
        let new = try XCTUnwrap(view.element(id: "tooltip_1")?.renderObject as? LoomLayer)
        let order = new.superlayer?.sublayers ?? []
        return (try XCTUnwrap(order.firstIndex { $0 === old }), try XCTUnwrap(order.firstIndex { $0 === new }))
    }

    func testWithoutBelowTheRetiringViewStaysAboveTheNewOne() throws {
        let plain = try retiringIndexAndNew("fade/0.2/easeOut")
        XCTAssertGreaterThan(plain.old, plain.new)
        let sunk = try retiringIndexAndNew("fade/0.2/easeOut+below")
        XCTAssertLessThan(sunk.old, sunk.new)
    }

    func testAnExitWithBelowSinksUnderTheNewSiblingsSharingItsIdPrefix() throws {
        let view = try make("""
        state tips = [0]
        ZStack {
            for t in tips key t {
                Rect().frame(width: 80, height: 20).fill(.blue).transition("fade|fade/0.2/easeOut+below").animation(0.2).id("tooltip_\\(t)")
            }
        }
        """)
        let old = try XCTUnwrap(view.element(id: "tooltip_0")?.renderObject as? LoomLayer)
        view.runtime.set("tips", .list([.int(1)]))
        view.updateNow()
        let new = try XCTUnwrap(view.element(id: "tooltip_1")?.renderObject as? LoomLayer)
        let host = try XCTUnwrap(new.superlayer)
        XCTAssertTrue(old.superlayer === host)
        let order = host.sublayers ?? []
        XCTAssertLessThan(try XCTUnwrap(order.firstIndex { $0 === old }), try XCTUnwrap(order.firstIndex { $0 === new }))
        let fade = try XCTUnwrap(old.animation(forKey: "retire") as? CABasicAnimation)
        XCTAssertEqual(fade.duration, 0.2)
        XCTAssertEqual(fade.timingFunction, CAMediaTimingFunction(name: .easeOut))
    }

    func testAnExitDriftsAlongBothAxes() throws {
        let view = try make("""
        state shown = true
        ZStack { if shown { Rect().frame(width: 40, height: 40).transition("fade|fade/0.2+x10+y-6").animation(0.2).id("pill") } }
        """)
        let layer = try XCTUnwrap(view.element(id: "pill")?.renderObject as? LoomLayer)
        view.runtime.set("shown", .bool(false))
        view.updateNow()
        let drift = try XCTUnwrap(layer.animation(forKey: "retireDrift") as? CABasicAnimation)
        XCTAssertEqual((drift.toValue as? NSValue)?.pointValue, CGPoint(x: 10, y: -6))
    }
}
