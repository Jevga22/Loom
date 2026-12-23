import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class TouchRowsTests: XCTestCase {
    private func elements(_ source: String) throws -> (runtime: LoomRuntime, named: [String: Element]) {
        let runtime = LoomRuntime(document: try LoomCompiler.compile(source), trust: .app)
        for list in runtime.lazyForEaches { for index in 0..<list.rowCount { runtime.realize(list, row: index) } }
        _ = runtime.flush()
        var named: [String: Element] = [:]
        runtime.root.forEachDescendant { if !$0.style.id.isEmpty { named[$0.style.id] = $0 } }
        return (runtime, named)
    }

    func testTheRowsOfAShiftedListAreTouchedDownToTheirLayers() throws {
        let row = "VStack { Rect().id(\"NAME\\(r)\") }.id(\"NAMEbox\\(r)\")"
        func rows(_ name: String) -> String { "List { for r in range(3) key r { \(row.replacingOccurrences(of: "NAME", with: name)) } }.id(\"\(name)list\")" }
        let (runtime, named) = try elements("""
        VStack {
            ScrollView { VStack { Rect().id("head") \(rows("a")) \(rows("b")) }.id("column") }.id("scroll")
            ScrollView { \(rows("c")) }.id("other")
        }
        """)
        let scroll = try XCTUnwrap(named["scroll"])
        func touched() -> [String] { named.filter { $0.value.touched }.keys.sorted() }
        func clear() {
            runtime.root.touched = false
            runtime.root.forEachDescendant { $0.touched = false }
        }
        clear()
        named["abox1"]?.renderObject = NSObject()
        named["column"]?.renderObject = NSObject()
        scroll.touchRows(of: runtime.lazyForEaches)
        XCTAssertEqual(touched(), ["a0", "a2", "abox0", "abox1", "abox2", "alist", "b0", "b1", "b2", "bbox0", "bbox1", "bbox2", "blist", "column"])
        XCTAssertEqual(runtime.lazyForEaches.map(\.touched), [true, true, false])
        XCTAssertFalse(runtime.root.touched)
        clear()
        try XCTUnwrap(named["other"]).touchRows(of: runtime.lazyForEaches)
        XCTAssertEqual(touched(), ["c0", "c1", "c2", "cbox0", "cbox1", "cbox2", "clist"])
    }
}
