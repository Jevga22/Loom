import XCTest
@testable import LoomCore

final class VMSafetyTests: XCTestCase {
    func testStandaloneBindingsRestoreTheOuterEnvironment() {
        final class Host: LoomEnvironment {
            var calls: [Int32] = []
            func localized(_ key: String) -> String { "outer" }
            func host(_ index: Int32, _ args: [Value]) -> Value {
                calls.append(index)
                let nested = Expr(code: [.local(0), .call(.l10n, 1)])
                return VM.eval(nested, slots: [], locals: args, env: DefaultEnvironment(strings: ["key": "inner"]))
            }
        }
        let host = Host()
        let expr = Expr(code: [.push("key"), .host(3, 1), .push("key"), .call(.l10n, 1), .makeList(2)])
        XCTAssertEqual(VM.eval(expr, slots: [], locals: [], env: host), .list(["inner", "outer"]))
        XCTAssertEqual(host.calls, [3])
        XCTAssertEqual(VM.eval(Expr(code: [.host(-1, 0)]), slots: [], locals: [], env: host), .null)
        XCTAssertEqual(host.calls, [3])
    }
}
