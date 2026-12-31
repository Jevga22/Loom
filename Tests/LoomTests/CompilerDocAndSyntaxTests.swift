import XCTest
import LoomCore
@testable import LoomCompiler

final class CompilerDocAndSyntaxTests: XCTestCase {
    func testAQuestionReadsEachPageOfTheHostOnce() throws {
        let previous = LoomHostProfile.current
        defer { LoomHostProfile.current = previous }
        var reads = 0
        var page = "## Sample\nZzfixture zzfixture\nZZFIXTURE"
        LoomHostProfile.current = LoomHostProfile(name: "Sample", prelude: { nil }, docs: [
            "example": {
                reads += 1
                return page
            }
        ], libraries: { LoomLibraries.standard })
        let missed = try XCTUnwrap(LoomDocs.lookup("grep ZZfixture zzmissing zzfixture"))
        XCTAssertEqual(reads, 1)
        XCTAssertEqual(missed.components(separatedBy: "\n").filter { $0.hasPrefix("- ") }, [
            "- zzfixture: 2 lines; `loomc docs search zzfixture`",
            "- zzmissing: no lines",
            "- zzfixture: 2 lines; `loomc docs search zzfixture`",
        ])
        page = "## Sample\nzzfixture zzmissing"
        XCTAssertTrue(try XCTUnwrap(LoomDocs.lookup("grep zzfixture zzmissing")).contains("example › Sample: zzfixture zzmissing"))
        XCTAssertEqual(reads, 2)
        XCTAssertTrue(LoomDocs.noMatches("zzabsent").hasSuffix(", example."))
        XCTAssertEqual(reads, 2)
        XCTAssertTrue(LoomDocs.noMatches("zzabsent zzfixture").contains("\n- zzfixture: 1 lines;"))
        XCTAssertEqual(reads, 3)
        XCTAssertEqual(LoomDocs.text("example"), page)
        XCTAssertEqual(reads, 4)
    }

    func testAHostWithoutAGuideIsNotAMissingProfile() throws {
        let previous = LoomHostProfile.current
        defer { LoomHostProfile.current = previous }
        LoomHostProfile.current = .engine
        XCTAssertTrue(try XCTUnwrap(LoomDocs.text("prelude")).hasPrefix("No host profile is loaded"))
        LoomHostProfile.current = LoomHostProfile(name: "Shop", prelude: { "component PriceBadge(price: string) { Text(price) }" },
                                                  libraries: { LoomLibraries.standard })
        XCTAssertTrue(try XCTUnwrap(LoomDocs.text("reference")).contains("PriceBadge"))
        XCTAssertTrue(try XCTUnwrap(LoomDocs.text("prelude")).hasPrefix("The loaded host has no guide to its prelude."))
        LoomHostProfile.current = LoomHostProfile(name: "Shop", prelude: { nil }, preludeDocs: { "# Shop" }, libraries: { LoomLibraries.standard })
        XCTAssertEqual(LoomDocs.text("prelude"), "# Shop")
    }
}
