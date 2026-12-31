import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class ShortCircuitTests: XCTestCase {
    static func shortCircuits(_ code: [Instr]) -> Int {
        code.filter { if case .shortCircuit = $0 { return true } else { return false } }.count
    }

    func testFormat10IsWrittenOnlyForShortCircuits() throws {
        func version(_ data: Data) -> UInt16 { UInt16(data[4]) | UInt16(data[5]) << 8 }
        let plain = try LoomCompiler.compile(#"state a = false\#nstate b = 1\#nText("\(a && b) \(a ?? 2)")"#).encoded()
        XCTAssertLessThan(version(plain), 10)
        let lazy = try LoomCompiler.compile(#"state a = false\#nstate b = 1\#nText("\(a && b > 0)")"#)
        let data = lazy.encoded()
        XCTAssertEqual(version(data), 10)
        let decoded = try Document(data: data)
        XCTAssertEqual(decoded, lazy)
        XCTAssertEqual(decoded.encoded(), data)
        var older = data
        older[4] = 9
        XCTAssertThrowsError(try Document(data: older))
    }

    func testCorruptShortCircuitsAreRejected() throws {
        let lazy = try LoomCompiler.compile(#"state a = false\#nstate b = 1\#nText("\(a && b > 0)")"#)
        let index = try XCTUnwrap(lazy.exprs.firstIndex { ShortCircuitTests.shortCircuits($0.code) > 0 })
        var backwards = lazy
        backwards.exprs[index] = Expr(code: [.slot(0), .shortCircuit(.and, 0), .slot(1)])
        XCTAssertThrowsError(try Document(data: backwards.encoded()))
        var beyond = lazy
        beyond.exprs[index] = Expr(code: [.slot(0), .shortCircuit(.or, 9), .slot(1)])
        XCTAssertThrowsError(try Document(data: beyond.encoded()))
        var wrongOperator = lazy
        wrongOperator.exprs[index] = Expr(code: [.slot(0), .shortCircuit(.add, 3), .slot(1)])
        XCTAssertThrowsError(try Document(data: wrongOperator.encoded()))
    }
}
