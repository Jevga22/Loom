import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class IntegerOrderingTests: XCTestCase {
    func testIntegerPowersAreExact() throws {
        let expression = Expr(code: [.slot(0), .slot(1), .call(.pow, 2)])
        let cases: [(Int, Int, Value)] = [
            (10, 18, .int(1_000_000_000_000_000_000)), (3, 39, .int(4_052_555_153_018_976_267)), (-3, 39, .int(-4_052_555_153_018_976_267)),
            (2, 62, .int(1 << 62)), (-2, 63, .int(.min)), (2, 63, .double(9_223_372_036_854_775_808)), (.min, 1, .int(.min)),
            (0, 0, .int(1)), (1, .max, .int(1)), (-1, .max, .int(-1)), (0, .max, .int(0)), (2, -1, .double(0.5)), (0, -1, .null)
        ]
        for (base, exponent, expected) in cases {
            let slots: [Value] = [.int(base), .int(exponent)]
            XCTAssertEqual(VM.eval(expression, slots: slots, locals: [], env: nil), expected, "\(base) \(exponent)")
        }
    }

    func testNegatingTheSmallestIntegerOverflowsToADouble() throws {
        let negation = Expr(code: [.slot(0), .unary(.neg)])
        let floored = Expr(code: [.slot(0), .unary(.neg), .call(.floor, 1)])
        let cases: [(Int, Value)] = [
            (.min, .double(9_223_372_036_854_775_808)), (.min + 1, .int(.max)), (.max, .int(-.max)), (-1, .int(1)), (0, .int(0)),
        ]
        for expression in [negation, floored] {
            for (input, expected) in cases {
                let slots: [Value] = [.int(input)]
                XCTAssertEqual(VM.eval(expression, slots: slots, locals: [], env: nil), expected, "vm \(input)")
            }
        }
        let constant = Expr(code: [.push(.int(.min)), .unary(.neg)])
        XCTAssertEqual(VM.eval(constant, slots: [], locals: [], env: nil), .double(9_223_372_036_854_775_808))
    }

    func testRoundingPreservesExactIntegerInputs() {
        let large = (1 << 53) + 1
        for fn in [Builtin.round, .floor, .ceil] {
            let expression = Expr(code: [.slot(0), .call(fn, 1)])
            for value in [Int.min, -large, large, Int.max] {
                XCTAssertEqual(VM.eval(expression, slots: [.int(value)], locals: [], env: nil), .int(value), "\(fn) \(value)")
            }
            XCTAssertEqual(VM.eval(expression, slots: [.double(-1.5)], locals: [], env: nil), .int(fn == .ceil ? -1 : -2))
        }
    }

    func testSortByPreservesStableIntegerRanksAndMixedKeyFallback() {
        let sort = Expr(code: [.slot(0), .each(.sortBy, 0, 0)])
        let field = Expr(code: [.local(0), .field("rank")])
        let large = 1 << 53
        let ranks = [Int.min, large + 1, -1, 0, Int.max, large, 1, large + 1]
        for count in [0, 1, 63, 64, 65, 513] {
            for change in [0, count / 2, count - 1, count] {
                var keys = (0..<count).map { Value.int(ranks[$0 % ranks.count]) }
                if keys.indices.contains(change) { keys[change] = .double(Double(large)) }
                let rows = keys.indices.map { Value.record(["rank": keys[$0], "id": .int($0)]) }
                func rank(_ i: Int) -> Int { i == change ? large : ranks[i % ranks.count] }
                let expected = keys.indices.sorted { rank($0) < rank($1) }.map { rows[$0] }
                var work = 0
                let result = VM.eval(sort, slots: [.list(rows)], locals: [], env: nil, program: [field], work: &work)
                XCTAssertEqual(result, .list(expected))
                XCTAssertEqual(work, 2 + 2 * count)
            }
        }
    }

    func testSortByFieldRespectsLocalsStringCostsAndWorkLimit() {
        let sort = Expr(code: [.slot(0), .each(.sortBy, 0, 1)])
        let field = Expr(code: [.local(1), .field("count")])
        let long = Value.string(String(repeating: "a", count: 64))
        let short = Value.string("ab")
        let record = Value.record(["count": .int(2)])
        let rows: [Value] = [long, short, record, .string("x")]
        var work = 0
        let result = VM.eval(sort, slots: [.list(rows)], locals: [.int(3)], env: nil, program: [field], work: &work)
        XCTAssertEqual(result, .list([.string("x"), short, record, long]))
        XCTAssertEqual(work, 12)
        let captured = Expr(code: [.local(0), .field("count")])
        XCTAssertEqual(VM.eval(sort, slots: [.list(rows)], locals: [short], env: nil, program: [captured]), .list(rows))
        work = 0
        let tooMany = [Value](repeating: long, count: VM.stepLimit / 4)
        XCTAssertEqual(VM.eval(sort, slots: [.list(tooMany)], locals: [], env: nil, program: [field], work: &work), .null)
        XCTAssertEqual(work, VM.stepLimit + 2)
    }

    func testSortByComputedAndTextKeysKeepsTheOriginalRows() {
        let sort = Expr(code: [.slot(0), .each(.sortBy, 0, 0)])
        let rows: [Value] = [
            .record(["id": .int(1), "rank": .int(1), "name": .string("é")]),
            .record(["id": .int(2), "rank": .int(4), "name": .string("a")]),
            .record(["id": .int(3), "rank": .int(4), "name": .string("e\u{301}")])
        ]
        func ordered(_ code: [Instr]) -> Value {
            VM.eval(sort, slots: [.list(rows)], locals: [], env: nil, program: [Expr(code: code)])
        }
        XCTAssertEqual(ordered([.local(0), .field("rank"), .unary(.neg)]), .list([rows[1], rows[2], rows[0]]))
        XCTAssertEqual(ordered([.local(1), .unary(.neg)]), .list([rows[2], rows[1], rows[0]]))
        XCTAssertEqual(ordered([.local(0), .field("name")]), .list([rows[1], rows[0], rows[2]]))
    }

    func testSortByKeepsSourceOrderForTiesAcrossProjectionEdits() throws {
        let doc = try LoomCompiler.compile("""
        state rows = []
        ScrollView { List { for row in sortBy(rows, r => r.rank) key row.id { Text(row.id) } } }
        """)
        let sort = Expr(code: [.slot(0), .each(.sortBy, 0, 0)])
        let key = Expr(code: [.local(0), .field("rank")])
        let large = 1 << 53
        let cases: [(ranks: [Value], order: [Int])] = [
            ([.int(.max), .int(.min), 0, .int(.max), -1, .int(.min)], [3, 0, 2, 3, 1, 0]),
            (["é", "z", "e\u{301}", "a", "z", "é"], [2, 1, 2, 0, 1, 2]),
            ([.int(large + 1), .double(Double(large)), .int(large), .double(-0.5), .int(large + 1)], [2, 1, 1, 0, 2]),
            ([30, 10, .null, 20, .null, 5], [3, 1, 4, 2, 4, 0])
        ]
        for (ranks, positions) in cases {
            func row(_ i: Int) -> Value {
                .record(["id": .int(i), "rank": ranks[i]])
            }
            var indices = Array(ranks.indices.dropLast())
            let runtime = LoomRustSession(document: doc, initialState: ["rows": .list(indices.map(row))], trust: .app)
            _ = runtime.flush()
            let list = try XCTUnwrap(runtime.lazyForEaches.first)
            func verify() {
                let expected = indices.sorted { positions[$0] < positions[$1] }.map(row)
                let result = VM.eval(sort, slots: [.list(indices.map(row))], locals: [], env: nil, program: [key])
                XCTAssertEqual(result, .list(expected))
                let projected = runtime.projectedLocals(list)?.compactMap { $0.dropLast().last }
                XCTAssertEqual(projected, expected)
            }
            let last = indices.count
            XCTAssertTrue(runtime.applyListOps("rows", [.insert(at: last, record: row(last))]))
            indices.append(last)
            _ = runtime.flush()
            verify()
            XCTAssertTrue(runtime.applyListOps("rows", [.move(key: .int(last), to: 0, from: last)]))
            indices.insert(indices.removeLast(), at: 0)
            _ = runtime.flush()
            verify()
        }
    }
}
