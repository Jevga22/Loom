import LoomCompiler
@testable import LoomCore
import XCTest

private final class Clocks {
    var running = 0

    func make(_ intervalMs: Double, _ aligned: Bool, _ fire: @escaping () -> Bool) -> () -> Void {
        running += 1
        return { self.running -= 1 }
    }
}

final class IdleClockLintTests: XCTestCase {
    private func messages(_ source: String, _ libraries: LoomLibraries = .standard, trust: LoomTrust = .app) throws -> [String] {
        var found: [String] = []
        _ = try LoomCompiler.compile("import time\n" + source, libraries: libraries, trust: trust, warnings: { found.append($0.message) })
        return found
    }

    private func running(_ source: String, _ libraries: LoomLibraries = .standard, after events: [(name: String, arguments: [Value])] = [], state name: String = "clock") throws -> (clocks: Int, value: Value?) {
        let clocks = Clocks()
        LoomStandardLibrary.clockFactory = clocks.make
        defer { LoomStandardLibrary.clockFactory = nil }
        let document = try LoomCompiler.compile("import time\n" + source, libraries: libraries)
        let runtime = LoomTestPage(document: document, libraries: libraries, trust: .app)
        runtime.activateSources()
        runtime.flush()
        for event in events {
            XCTAssertTrue(runtime.handle(event.name, event.arguments))
            runtime.flush()
        }
        return (clocks.running, runtime.value(of: name))
    }

    func testTheAdviceToPassAConditionStopsAndStartsTheClock() throws {
        for call in ["time.now(1000, open)", "time.tick(1000, 0, 0, open)"] {
            let source = "state open = false\nstate clock = 0 from \(call)\nstate at = 0\non show(value) { open = value }\non save() { at = clock }\nText(\"\\(at)\")"
            XCTAssertEqual(try messages(source), [], call)
            XCTAssertEqual(try running(source).clocks, 0, call)
            XCTAssertEqual(try running(source, after: [("show", [.bool(true)])]).clocks, 1, call)
            XCTAssertEqual(try running(source, after: [("show", [.bool(true)]), ("show", [.bool(false)])]).clocks, 0, call)
        }
    }

    func testTheAdviceToPassTrueKeepsTheClock() throws {
        for call in ["time.now(1000, true)", "time.tick(1000, 0, 0, true)"] {
            let source = "state clock = 0 from \(call)\nstate at = 0\non save() { at = clock }\nText(\"\\(at)\")"
            XCTAssertEqual(try messages(source), [], call)
            XCTAssertEqual(try running(source).clocks, 1, call)
        }
    }

    func testTheAdviceToReadTheTimeInTheActionNeedsNoClock() throws {
        let host = LoomLibrary(name: "host", summary: "Host", functions: [LoomFunction("now", returnType: "double", summary: "Now")])
        let libraries = LoomLibraries([host])
        libraries.implement("host.now") { _ in .double(1234) }
        let read = "state at = 0\non save() { at = host.now() }\nText(\"\\(at)\")"
        XCTAssertEqual(try messages("import host\n" + read, libraries), [])
        let date = try running("import host\n" + read, libraries, after: [("save", [])], state: "at")
        XCTAssertEqual(date.clocks, 0)
        XCTAssertEqual(date.value, .double(1234))

        let media = "state at = 0\non save() { at = time.media() }\nText(\"\\(at)\")"
        XCTAssertEqual(try messages(media), [])
        let uptime = try running(media, after: [("save", [])], state: "at")
        XCTAssertEqual(uptime.clocks, 0)
        XCTAssertGreaterThan(uptime.value?.asDouble ?? 0, 0)
    }

    func testALabelInTheCallIsIgnored() throws {
        func source(_ call: String) -> String { "state open = false\nstate clock = 0 from \(call)\nText(\"a\")" }
        XCTAssertEqual(try LoomCompiler.compile("import time\n" + source("time.tick(1000, running: open)")).sources,
                       try LoomCompiler.compile("import time\n" + source("time.tick(1000, open)")).sources)
        XCTAssertEqual(try running(source("time.tick(1000, running: open)")).clocks, 1)
    }

    func testTheExamplesOfTheGuideWarnAndStaySilent() throws {
        let page = try XCTUnwrap(LoomDocs.page("state")).replacingOccurrences(of: "\r\n", with: "\n")
        let section = try XCTUnwrap(page.components(separatedBy: "### A clock nothing reads").last)
        let blocks = section.components(separatedBy: "```loom\n").dropFirst().map { $0.components(separatedBy: "```")[0] }
        XCTAssertEqual(blocks.count, 2)
        var counts: [Int] = []
        for block in blocks {
            var found: [CompileError] = []
            _ = try LoomCompiler.compile(block, warnings: { found.append($0) })
            counts.append(found.count)
        }
        XCTAssertEqual(counts, [1, 0])
    }
}
