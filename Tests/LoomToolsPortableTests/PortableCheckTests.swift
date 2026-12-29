import Foundation
import LoomCompiler
import LoomCore
@_spi(LoomTools) import LoomUI
@testable import LoomTools
import XCTest

final class PortableCheckTests: XCTestCase {
    private let lateRow = """
    import time
    state rows = [1, 2]
    state details = [:]
    ScrollView {
        List {
            for row in rows key row {
                if details[row] == nil {
                    Rect().frame(height: 24).onAppear { details[row] = await time.sleep(250) }
                } else {
                    Text("Ready").frame(height: 64)
                }
            }
        }
    }.frame(height: 200)
    VStack { for item in rows key item { Text(item) } }
    """

    func testOnlyCheckAndEditorValidationRunPerformanceWarnings() throws {
        let folder = try temporaryFolder()
        _ = try write("late.loom", lateRow, in: folder)
        let compiled = LoomPortableCommandLine.run(["loomc", "late.loom", "-o", "late.loomb"], currentDirectory: folder)
        XCTAssertEqual(compiled.exitCode, 0, compiled.stderr)
        XCTAssertFalse(compiled.stderr.contains("This list row changes height"), compiled.stderr)
        XCTAssertTrue(compiled.stderr.contains("This for loop builds every row"), compiled.stderr)
        XCTAssertTrue(FileManager.default.fileExists(atPath: folder.appendingPathComponent("late.loomb").path))
        let checked = LoomPortableCommandLine.run(["loomc", "check", "late.loom", "--json"], currentDirectory: folder)
        XCTAssertEqual(checked.exitCode, 0, checked.stdout + checked.stderr)
        let issues = try XCTUnwrap(try parseJSON(checked.stdout)["issues"] as? [[String: Any]])
        XCTAssertEqual(issues.filter { ($0["message"] as? String)?.hasPrefix("This list row changes height") == true && ($0["severity"] as? String) == "warning" }.count, 1)
        let previous = LoomCompilation.lastWarnings
        defer { LoomCompilation.lastWarnings = previous }
        let plain = try LoomCompilation.inProcess(lateRow, prelude: nil, libraries: nil, trust: .app, modules: nil, sourceID: nil, moduleParseCache: nil, shaderError: { _ in nil })
        XCTAssertFalse(LoomCompilation.lastWarnings.contains { $0.message.hasPrefix("This list row changes height") })
        let (editor, warnings) = try LoomCompilation.capturingWarnings {
            try LoomCompilation.inProcess(lateRow, prelude: nil, libraries: nil, trust: .app, modules: nil, sourceID: nil, moduleParseCache: nil, shaderError: { _ in nil })
        }
        XCTAssertEqual(plain.document.encoded(), editor.document.encoded())
        XCTAssertEqual(warnings.filter { $0.message.hasPrefix("This list row changes height") }.count, 1)
    }

    func testScreenWorkersKeepTheOrderAndRunEveryItemOnce() {
        for count in [0, 1, 2, 7, 500] {
            for workers in [0, 1, 2, 6, 64] {
                XCTAssertEqual(LoomScreenWorkers.map(Array(0..<count), workers: workers) { $0 * 3 }, (0..<count).map { $0 * 3 })
            }
        }
        XCTAssertGreaterThanOrEqual(LoomScreenWorkers.available, 1)
        XCTAssertLessThanOrEqual(LoomScreenWorkers.available, LoomScreenWorkers.limit)
    }
}
