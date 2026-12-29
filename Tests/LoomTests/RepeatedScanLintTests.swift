import LoomCompiler
import LoomCore
import XCTest

final class RepeatedScanLintTests: XCTestCase {
    private static let state = "state items = []\nstate others = []\nstate me = 1\nstate open = false\n"

    private static func list(_ row: String, over items: String = "items") -> String {
        "ScrollView { List { for row in \(items) key row.id { \(row) } } }"
    }

    private func warnings(_ source: String, modules: LoomModuleResolver? = nil) throws -> [CompileError] {
        var found: [CompileError] = []
        _ = try LoomCompiler.compile(Self.state + source, modules: modules, performanceChecks: true, warnings: { found.append($0) })
        return found.filter { $0.message.contains("goes through the whole list ") }
    }

    func testLongNamesAreNotCopiedAtEveryCall() throws {
        let long = String(repeating: "n", count: 60_000), parameters = (0..<16).map { "\(long)\($0)" }.joined(separator: ", ")
        let states = (0..<30).map { "state s\($0) = []\n" }.joined(), searches = (0..<30).map { "sum(s\($0), x => x)" }.joined(separator: " + ")
        let calls = String(repeating: "Text(str(f(\((0..<16).map(String.init).joined(separator: ", ")))))\n", count: 1000)
        let source = states + "func f(\(parameters)) = \(searches)\n" + Self.list("Text(str(sum(items, x => x.size)))") + "\nVStack { \(calls) }"
        let start = DispatchTime.now().uptimeNanoseconds
        _ = try LoomCompiler.compile(Self.state + source)
        let middle = DispatchTime.now().uptimeNanoseconds
        XCTAssertEqual(try warnings(source).count, 1)
        XCTAssertLessThan(DispatchTime.now().uptimeNanoseconds - middle, 3 * (middle - start))
    }
}
