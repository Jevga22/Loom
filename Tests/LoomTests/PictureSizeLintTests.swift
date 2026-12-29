import LoomCore
import XCTest
@testable import LoomCompiler

final class PictureSizeLintTests: XCTestCase {
    private let declarations = """
    state photo = "photo:1"
    state avatar = "avatar:1"
    state rows = []
    state loading = false
    component PhotoCard(name) { VStack { Image(name).contentMode("fill") } }

    """

    func testOrdinaryCompileSkipsPictureSizeCheck() throws {
        let bad = declarations + "VStack { Image(\"photo:1\") }"
        let ordinary = try LoomCompiler.compile(bad)
        var defaultWarnings: [CompileError] = []
        let withDefaultWarnings = try LoomCompiler.compile(bad, warnings: { defaultWarnings.append($0) })
        var checkedWarnings: [CompileError] = []
        let checked = try LoomCompiler.compile(bad, performanceChecks: true, warnings: { checkedWarnings.append($0) })
        XCTAssertEqual(ordinary.encoded(), checked.encoded())
        XCTAssertEqual(withDefaultWarnings.encoded(), checked.encoded())
        XCTAssertEqual(defaultWarnings.filter { $0.message.contains("or a placeholder:") }.count, 0)
        XCTAssertEqual(checkedWarnings.filter { $0.message.contains("or a placeholder:") }.count, 1)
    }
}
