import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class ValueChangeTests: XCTestCase {
    private func runtime(_ source: String) throws -> LoomRustSession {
        let rt = try loomRuntime(source, trust: .app, encoded: true)
        _ = rt.flush()
        return rt
    }

    private func set(_ rt: LoomRustSession, _ name: String, _ value: Value) {
        rt.set(name, value)
        _ = rt.flush()
    }

    func testRunsOnceAfterTheUpdateInWhichTheValueChangedWithOldAndNewValues() throws {
        let rt = try runtime("""
        state a = 0
        state other = 0
        state runs = 0
        state seen = []
        Text("x").onChange(of: a * 2) { runs += 1; seen.append([oldValue, newValue]) }
        """)
        XCTAssertEqual(rt.value(of: "runs"), .int(0))
        set(rt, "other", .int(3))
        XCTAssertEqual(rt.value(of: "runs"), .int(0))
        set(rt, "a", .int(1))
        XCTAssertEqual(rt.value(of: "runs"), .int(1))
        XCTAssertEqual(rt.value(of: "seen"), .list([.list([.int(0), .int(2)])]))
        set(rt, "a", .int(1))
        XCTAssertEqual(rt.value(of: "runs"), .int(1))
        set(rt, "a", .int(4))
        XCTAssertEqual(rt.value(of: "seen"), .list([.list([.int(0), .int(2)]), .list([.int(2), .int(8)])]))
    }

    func testEachWatcherOnOneViewRunsItsOwnBlock() throws {
        let rt = try runtime("""
        state a = 0
        state b = 0
        state log = []
        Text("x").onChange(of: a) { log.append("a") }.onChange(of: b) { log.append("b") }
        """)
        set(rt, "b", .int(1))
        XCTAssertEqual(rt.value(of: "log"), .list([.string("b")]))
        set(rt, "a", .int(1))
        XCTAssertEqual(rt.value(of: "log"), .list([.string("b"), .string("a")]))
    }

    func testWritesOfTheBlockShowInTheSameFlushAndASelfFeedingWatcherStops() throws {
        let rt = try runtime("""
        state a = 0
        state tick = 5
        state n = 0
        Text("\\(tick)").onChange(of: a) { tick = 0 }.id("t")
        Text("loop").onChange(of: n) { n += 1 }
        """)
        set(rt, "a", .int(1))
        XCTAssertEqual(rt.value(of: "tick"), .int(0))
        XCTAssertEqual(rt.root.children.first?.style.text, "0")
        XCTAssertFalse(rt.hasPendingChanges)
        set(rt, "n", .int(1))
        XCTAssertGreaterThan(rt.value(of: "n")?.asInt ?? 0, 1)
        XCTAssertLessThan(rt.value(of: "n")?.asInt ?? 0, 20)
    }

    func testAViewCreatedLaterDoesNotRunOnItsFirstValue() throws {
        let rt = try runtime("""
        state show = false
        state a = 1
        state runs = 0
        VStack { if show { Text("x").onChange(of: a) { runs += 1 } } }
        """)
        set(rt, "show", .bool(true))
        XCTAssertEqual(rt.value(of: "runs"), .int(0))
        set(rt, "a", .int(2))
        XCTAssertEqual(rt.value(of: "runs"), .int(1))
    }

    func testTheBlockIsNotATapAndTheModifierNeedsAnAction() throws {
        let rt = try runtime("""
        state a = 0
        Text("x").onChange(of: a) { a = 0 }
        """)
        XCTAssertNil(rt.root.children.first?.style.onTap)
        XCTAssertThrowsError(try LoomCompiler.compile("state a = 0\nText(\"x\").onChange(of: a)"))
    }

    func testAConstantWatcherBeforeAnotherDoesNotShiftTheBlocks() throws {
        let rt = try runtime("""
        state b = 0
        state log = []
        component Watched(key) { Text("x").onChange(of: key) { log.append("inner") }.onChange(of: b) { log.append("b") } }
        VStack {
            Text("x").onChange(of: 1) { log.append("one") }.onChange(of: b) { log.append("b") }
            Watched(key: "fixed")
        }
        """)
        set(rt, "b", .int(1))
        XCTAssertEqual(rt.value(of: "log"), .list([.string("b"), .string("b")]))
    }

    func testAValueThatChangesWithTheEnvironmentAsksForAnUpdate() throws {
        final class Delegate: LoomRuntimeDelegate {
            var flushes = 0
            func loomRuntimeNeedsFlush(_ runtime: LoomRustSession) { flushes += 1 }
            func loomRuntime(_ runtime: LoomRustSession, emitted name: String, args: [Value]) {}
            func loomRuntimeWillScheduleActions(_ runtime: LoomRustSession) {}
        }
        let doc = try LoomCompiler.compile("state runs = 0\nText(\"x\").onChange(of: l10n(\"Key\")) { runs += 1 }")
        let strings = DefaultEnvironment(strings: ["Key": "one"])
        let rt = LoomRustSession(document: doc, environment: strings, trust: .app)
        _ = rt.flush()
        let delegate = Delegate()
        rt.delegate = delegate
        strings.strings["Key"] = "two"
        rt.refreshEnvironment()
        XCTAssertGreaterThan(delegate.flushes, 0)
        _ = rt.flush()
        XCTAssertEqual(rt.value(of: "runs"), .int(1))
    }
}
