#if LOOM_CAPTURE
import Foundation
import LoomCore
import XCTest
@testable import LoomDesktop
@testable import LoomRenderer

final class DocumentTests: XCTestCase {
    private var folder: URL!

    override func setUpWithError() throws {
        folder = try temporaryFolder()
    }

    private func write(_ file: String, _ contents: String) throws {
        try contents.write(to: folder.appendingPathComponent(file), atomically: true, encoding: .utf8)
    }

    func testHeadlessCommandsBelongToTheCompiler() {
        let file = folder.appendingPathComponent("sample.loom").path
        for args in [["--test", file], [file, "--inspect"], [file, "--validate"], [file, "--budget"],
                     [file, "--record"], [file, "--journal", "log.json"], [file, "--profile"], ["--contract-test", file],
                     [file, "--drive"], [file, "--query", "kind=text"], [file, "--previews", "[]"], [file, "--data", "none"]] {
            XCTAssertThrowsError(try Options(args), args.joined(separator: " "))
            XCTAssertFalse(Options.usage.contains(args.first { $0.hasPrefix("--") } ?? ""))
        }
    }

    func testSizeSlotsKeepTheirValuesUntilTheSizeChanges() throws {
        try write("card.loom", """
        meta widthState = "width"
        meta heightState = "height"
        state width = 600
        state height = 640
        VStack { Rect().frame(width: width / 2, height: 10).id("bar") }
        """)
        let file = folder.appendingPathComponent("card.loom")
        var options = try Options([file.path])
        options.size = CGSize(width: 360, height: 500)
        let document = try Screen.compile(file, prelude: Prelude(nil))
        for keeps in [true, false] {
            let screen = try Screen(options, fixture: Screen.Fixture(document: document, scenario: Scenario(), registry: .standard, libraries: { $0 }, prepare: { _ in }, keepsSizeSlots: keeps))
            func slots(at size: CGSize) -> [Value?] {
                screen.frame(size, scale: 1, time: 0)
                return ["width", "height"].map { screen.runtime.value(of: $0) }
            }
            XCTAssertEqual(slots(at: CGSize(width: 360, height: 500)), keeps ? [.int(600), .int(640)] : [.int(360), .int(500)])
            XCTAssertEqual(try XCTUnwrap(screen.element(withId: "bar")).frame.width, keeps ? 300 : 180)
            XCTAssertEqual(slots(at: CGSize(width: 320, height: 500)), [.int(320), .int(500)])
        }
    }
}
#endif
