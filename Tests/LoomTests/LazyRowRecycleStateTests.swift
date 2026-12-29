import LoomCompiler
import LoomCore
import LoomGeometry
import XCTest

final class LazyRowRecycleStateTests: XCTestCase {
    func testRecycledRowReadsTheRefreshedEnvironment() throws {
        final class Host: LoomEnvironment {
            var language = "en"
            func localized(_ key: String) -> String { "\(key)-\(language)" }
            func imageSize(_ name: String) -> CGSize? { nil }
        }
        let host = Host()
        let (runtime, list) = try open("HStack { Text(it.title); Text(l10n(\"share\")) }")
        runtime.environment = host
        for i in 0..<2 { _ = runtime.realize(list, row: i) }
        _ = runtime.flush()
        runtime.unrealize(list, row: 0)
        host.language = "de"
        runtime.refreshEnvironment()
        _ = runtime.flush()
        let row = try XCTUnwrap(runtime.realize(list, row: 4))
        XCTAssertEqual(row.children.first?.children.map(\.style.text), ["t4", "share-de"])
    }
}
