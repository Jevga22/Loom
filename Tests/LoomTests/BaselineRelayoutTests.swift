import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class BaselineRelayoutTests: XCTestCase {
    static func frames(_ e: Element, _ into: inout [CGRect]) {
        if e.storedStyle.hidden {
            into.append(.null)
            return
        }
        into.append(e.frame)
        for c in e.children { frames(c, &into) }
    }

    static func settle(_ e: Element) {
        e.dirty = []
        e.touched = false
        for c in e.children { settle(c) }
    }

    func testBaselineRowChildrenAreRemeasuredWhenTheWidthReturns() throws {
        let document = try LoomCompiler.compile("""
        state b1 = true
        state b2 = false
        state s0 = "a"
        state s2 = "longwordwithoutanyspaces"
        state n2 = 37.5
        VStack {
        HStack(spacing: 4, align: .firstBaseline) {
        if b2 {
        Text("never shown end")
        } else {
        HStack(spacing: n2, align: .firstBaseline) {
        Text("\\(s2) end")
        Circle()
        }.frame(maxWidth: b1 ? .infinity : 120)
        Text(s0)
        }
        }
        }
        """)
        let runtime = LoomRuntime(document: document)
        let engine = LayoutEngine(measurer: RelayoutFuzzTests.Measurer())
        engine.layout(runtime.root, in: CGSize(width: 320, height: 800))
        Self.settle(runtime.root)
        engine.layout(runtime.root, in: CGSize(width: 150, height: 800))
        Self.settle(runtime.root)
        engine.layout(runtime.root, in: CGSize(width: 320, height: 800))
        var incremental: [CGRect] = []
        Self.frames(runtime.root, &incremental)

        let fresh = LoomRuntime(document: document)
        LayoutEngine(measurer: RelayoutFuzzTests.Measurer()).layout(fresh.root, in: CGSize(width: 320, height: 800))
        var expected: [CGRect] = []
        Self.frames(fresh.root, &expected)

        XCTAssertEqual(incremental, expected)
    }

    func testFillHeightChildrenOfABaselineRowUseTheHeightOfTheRow() throws {
        for tall in ["Image(\"icon\").fillHeight()", "VStack { Rect().frame(width: 9).fillHeight() }", "Rect().frame(width: 9, height: \"50%\")"] {
            let document = try LoomCompiler.compile("""
            state label = "a"
            VStack {
                HStack(spacing: 0, align: .firstBaseline) {
                    VStack(align: .trailing) {
                        HStack(spacing: 120, align: .firstBaseline) { Text("two words"); \(tall) }
                    }.frame(maxWidth: 8)
                    Text(label)
                }
            }
            """)
            let size = CGSize(width: 320, height: 800)
            let label = Value.string("one two three four five six seven eight nine ten")
            func frames(_ edits: [Value]) -> [CGRect] {
                let runtime = LoomRuntime(document: document)
                let engine = LayoutEngine(measurer: RelayoutFuzzTests.Measurer())
                for edit in edits {
                    runtime.set("label", edit)
                    _ = runtime.flush()
                    engine.layout(runtime.root, in: size)
                    Self.settle(runtime.root)
                }
                var out: [CGRect] = []
                Self.frames(runtime.root, &out)
                return out
            }
            XCTAssertEqual(frames([.string("a"), label]), frames([label]), tall)
        }
    }

    func testColumnsBelowABaselineAreNotMeasuredAgainAtTheSameSize() throws {
        func measurements(align: String) throws -> Int {
            let row = "HStack(align: .\(align)) { VStack { VStack { VStack { Text(\"one\"); Text(\"two\") }; Text(\"three\") }; Text(\"four\") }; Text(\"five\") }"
            let document = try LoomCompiler.compile("VStack {\n\(Array(repeating: row, count: 20).joined(separator: "\n"))\n}")
            let engine = LayoutEngine(measurer: RelayoutFuzzTests.Measurer())
            engine.layout(LoomRuntime(document: document).root, in: CGSize(width: 320, height: 800))
            return engine.measureCount
        }
        XCTAssertLessThanOrEqual(try measurements(align: "firstBaseline"), 2 * (try measurements(align: "center")))
    }
}
