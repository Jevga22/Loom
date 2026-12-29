@testable import LoomCore
import XCTest
@testable import LoomCompiler

final class ConstantLintTests: XCTestCase {
    private func warnings(_ source: String) throws -> [CompileError] {
        var found: [CompileError] = []
        _ = try LoomCompiler.compile("state wide = true\nstate name = \"a\"\n" + source, warnings: { found.append($0) })
        return found
    }

    func testTheRuleAgreesWithWhatRuns() throws {
        func style(_ modifier: String) throws -> Style {
            LoomTestPage(document: try LoomCompiler.compile("Text(\"a\")" + modifier), environment: DefaultEnvironment(strings: [:]), trust: .app).root.style.snapshot
        }
        let unknown = "nobody knows this"
        let words = ["linear", "easeIn", "easeOut", "easeInOut", "default", "spring", "smooth", "bouncy", "snappy", "interactive", "easeInEaseOut", "ease-in-out", "Linear", "cubic-bezier(0.1, 0.2, 0.3, 1)", "cubic-bezier(1)", "circular", "ease"]
        for word in words {
            let timed = try style(".animation(duration: 0.3, curve: \"\(word)\")").animationCurve
            let fallback = try style(".animation(duration: 0.3, curve: \"\(unknown)\")").animationCurve
            XCTAssertEqual(try warnings("Text(\"a\").animation(duration: 0.3, curve: \"\(word)\")").isEmpty, timed != fallback || word == "default", word)
            XCTAssertEqual(try warnings("Text(\"a\").animation(\"\(word)\")").isEmpty, try style(".animation(\"\(word)\")").animationCurve != nil, word)
            let moving = try style(".keyframes(x: [0, 1], duration: 1, curve: \"\(word)\")").keyframes
            let steady = try style(".keyframes(x: [0, 1], duration: 1, curve: \"\(unknown)\")").keyframes
            XCTAssertEqual(try warnings("Text(\"a\").keyframes(x: [0, 1], duration: 1, curve: \"\(word)\")").isEmpty, moving != steady || word == "linear", word)
        }
        for word in ["leading", "top", "start", "center", "middle", "trailing", "bottom", "end", "stretch", "fill", "left", "right", "centre", "justified"] {
            let aligned = try style(".textAlign(\"\(word)\")").textAlign
            XCTAssertEqual(try warnings("Text(\"a\").textAlign(\"\(word)\")").isEmpty, aligned != .start || ["leading", "top", "start"].contains(word), word)
        }
    }
}
