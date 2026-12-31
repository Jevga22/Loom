import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class KernelTests: XCTestCase {
    func testMinAndMaxSkipNilInEitherPosition() throws {
        let rt = try loomRuntime("""
        state out = [min(nil, 2), min(2, nil), max(nil, 2), min([nil, 3, 2]), max([nil, 2, 3])]
        VStack { Text("x") }
        """, trust: .app)
        _ = rt.flush()
        XCTAssertEqual(rt.value(of: "out"), .list([.int(2), .int(2), .int(2), .int(2), .int(3)]))
    }

    func testContainsHandlesChangingKeysWithinFilter() throws {
        let predicate = Expr(code: [.local(0), .push(.int(7)), .call(.contains, 2)])
        let filter = Expr(code: [.slot(0), .each(.filter, 0, 0)])
        let program = [predicate, filter]
        let keys = [Value](repeating: .int(4), count: 31)
        let hit = Value.list(keys + [.double(7)])
        let miss = Value.list(keys + [.int(8)])
        let rows = [Value](repeating: hit, count: 32) + [miss, hit, miss]
        let slots: [Value] = [.list(rows)]
        let expected = Value.list([Value](repeating: hit, count: 33))
        var work = 0
        XCTAssertEqual(VM.eval(filter, slots: slots, locals: [], env: nil, program: program, work: &work), expected)
    }

    func testRecursiveResultDoesNotChangeWhenTheExpressionGetsHot() throws {
        let rt = try loomRuntime("""
        state out = nil
        func sumTo(n) = n <= 0 ? 0 : n + sumTo(n - 1)
        on total(n) { out = map([n], x => sumTo(x)) }
        VStack { Text("depth") }
        """, trust: .app)
        _ = rt.flush()
        for round in 0..<20 {
            rt.handle("total", [.int(0)])
            rt.handle("total", [.int(31)])
            XCTAssertEqual(rt.value(of: "out"), .list([.int(496)]), "round \(round)")
        }
    }

    func testRuntimeKeepsValuesForHotHandlers() throws {
        let rt = try loomRuntime("""
        state ents = map(range(50), i => ["x": i, "v": i % 3])
        state total = 0
        on frame(dt) {
            ents = map(ents, e => ["x": e.x + e.v * dt, "v": e.v])
            total = sum(ents, e => e.x)
        }
        VStack { Text("\\(total)") }
        """, trust: .app)
        _ = rt.flush()
        for _ in 0..<40 { rt.handle("frame", [.double(0.5)]) }
        let ents = try XCTUnwrap(rt.value(of: "ents")?.asList)
        XCTAssertEqual(ents[4], .record(["x": .double(4 + 40 * 0.5), "v": .int(1)]))
        XCTAssertEqual(ents[3], .record(["x": .double(3), "v": .int(0)]))
        let expected = (0..<50).reduce(0.0) { (total: Double, index: Int) -> Double in
            total + Double(index) + Double(index % 3) * 20
        }
        XCTAssertEqual(rt.value(of: "total")?.asDouble, expected)
    }

    func testAccumulatedListStaysOverTheStepLimitWhenTheExpressionGetsHot() throws {
        let rt = try loomRuntime("""
        state n = 0
        state out = 0
        on collect(n) { out = reduce(range(n), [], (list, i) => list + [i]) }
        VStack { Text("steps") }
        """, trust: .user)
        _ = rt.flush()
        func overTheLimit(_ step: String) {
            rt.handle("collect", [.int(600)])
            XCTAssertEqual(rt.value(of: "out"), .list([.int(0)]), step)
            XCTAssertEqual(rt.lastActionError, "expression instruction limit", step)
        }
        rt.handle("collect", [.int(1)])
        overTheLimit("cold")
        for _ in 0..<20 { rt.handle("collect", [.int(1)]) }
        overTheLimit("hot")
    }
}
