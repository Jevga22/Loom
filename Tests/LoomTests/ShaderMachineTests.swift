import LoomCompiler
@testable import LoomCore
import XCTest

final class ShaderMachineTests: XCTestCase {
    func testWorkWithoutEndIsNeverCountedAsNone() throws {
        let loops = "for (int i = 0; i < 1024; i++) { for (int j = 0; j < 64; j++) {", call = "sum += wave51(1);"
        let waves = (0 ..< 52).map { "static float wave\($0)(float x) { float sum = 0; \(loops) \(String(repeating: $0 == 0 ? "sum = x; " : "sum = wave\($0 - 1)(x); ", count: 16)) } } return sum; }" }.joined(separator: "\n")
        for body in [call, "for (int i = 0; i < 0; i++) { \(call) } \(call)", "\(call) for (int i = 0; i < 2; i++) { sum += 1; }"] {
            let program = try LoomShaderLanguage.compile("\(waves)\nLOOM_FILL(s) { float sum = 0; \(body) return half4(sum); }", name: "s")
            XCTAssertEqual([program.work, try LoomShaderMachine(program).cost], [.infinity, .infinity], body)
        }
    }

    private func chain(_ branches: [Int]) -> LoomShaderProgram {
        let functions = branches.enumerated().map { i, count in
            let one = LoomShaderExpr.construct(.float4, [.float(1)])
            let inner: [LoomShaderStmt] = [.result(i == 0 ? one : .call(i - 1, []))]
            let body = (0 ..< count).reduce(inner) { body, _ in [.branch(.bool(true), body, []), .result(one)] }
            return LoomShaderFunction(parameters: 0, locals: [], returns: .float4, body: body)
        }
        return LoomShaderProgram(kind: .fill, globals: [], globalValues: [], functions: functions)
    }

    func testAChainOfCallsInsideBranchesIsRefused() throws {
        let long = chain(Array(repeating: 40, count: 128))
        XCTAssertNoThrow(try long.validate())
        XCTAssertThrowsError(try LoomShaderMachine(long))
    }

    func testTheDeepestProgramRunsInTheStackOfAWorker() throws {
        var branches = [40]
        while (try? LoomShaderMachine(chain(branches + [0]))) != nil { branches.append(0) }
        XCTAssertGreaterThan(branches.count, 80)
        let machine = try LoomShaderMachine(chain(branches)), done = expectation(description: "drawn")
        let thread = Thread {
            XCTAssertEqual(machine.run(), SIMD4(1, 1, 1, 1))
            done.fulfill()
        }
        thread.stackSize = 1 << 20
        thread.start()
        wait(for: [done], timeout: 10)
    }
}
