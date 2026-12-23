import LoomCompiler
import LoomCore
import LoomGeometry
import XCTest

final class LazyRowRecycleAppearanceTests: XCTestCase {
    func testReleasedRowsRunOnDisappearForTheirOwnItems() throws {
        let source = """
        state items = []
        state shown = []
        state gone = []
        ScrollView {
            List {
                for it in items key it.id {
                    Rect().frame(height: 40)
                        .onAppear { shown.append(it.id) }
                        .onDisappear { gone.append(it.id) }
                }
            }
        }
        """
        let items = (0..<200).map { Value.record(["id": .int($0)]) }
        let session = LoomLayoutSession(document: try LoomCompiler.compile(source), state: ["items": .list(items)],
                                        measurer: FixedMeasurer(), trust: .app, visibleRowsOnly: true)
        let runtime = session.runtime
        func numbers(_ name: String) -> [Int] { (runtime.value(of: name)?.asList ?? []).compactMap(\.asInt).sorted() }
        let viewport = CGSize(width: 100, height: 200)
        let root = session.layout(in: viewport)
        _ = session.runAppearanceHandlers()
        let first = numbers("shown")
        XCTAssertFalse(first.isEmpty)
        root.scrollOffset.y = 4_000
        _ = session.layout(in: viewport)
        _ = session.runAppearanceHandlers()
        XCTAssertGreaterThan(numbers("shown").count, first.count)
        XCTAssertEqual(numbers("gone"), first)
    }

    func testAViewRemovedByItsConditionReportsItsOwnItemWhenItsRowIsReused() throws {
        let source = """
        state items = []
        state playing = 3
        state stopped = []
        ScrollView {
            List {
                for it in items key it.id {
                    VStack(spacing: 0) {
                        Rect().frame(height: 40)
                        if playing == it.id { Rect().frame(height: 4).onDisappear { stopped.append(it.id) } }
                    }
                }
            }
        }
        """
        let items = (0..<200).map { Value.record(["id": .int($0)]) }
        let session = LoomLayoutSession(document: try LoomCompiler.compile(source), state: ["items": .list(items)],
                                        measurer: FixedMeasurer(), trust: .app, visibleRowsOnly: true)
        let runtime = session.runtime
        let viewport = CGSize(width: 100, height: 200)
        let root = session.layout(in: viewport)
        _ = session.runAppearanceHandlers()
        root.scrollOffset.y = 4_000
        runtime.set("playing", .null)
        _ = session.layout(in: viewport)
        _ = session.runAppearanceHandlers()
        XCTAssertEqual(runtime.value(of: "stopped"), .list([.int(3)]))
    }

    func testViewsThatLeaveTogetherReportInDocumentOrder() throws {
        let source = """
        state rows = [1, 2, 3, 4, 5, 6]
        state shown = true
        state gone = []
        VStack {
            if shown {
                for row in rows key row { Text("a").onDisappear { gone.append("a" + row) } }
                ScrollView { List { for row in rows key row { Text("b").onDisappear { gone.append("b" + row) } } } }.frame(height: 200)
                for row in rows key row { Text("c").onDisappear { gone.append("c" + row) } }
            }
        }
        """
        let document = try LoomCompiler.compile(source)
        func gone(_ steps: [(String, Value)]) -> [String] {
            let session = LoomLayoutSession(document: document, measurer: FixedMeasurer(), trust: .app, visibleRowsOnly: true)
            for (name, value) in [("shown", .bool(true))] + steps {
                session.runtime.set(name, value)
                _ = session.layout(in: CGSize(width: 100, height: 600))
                _ = session.runAppearanceHandlers()
            }
            return (session.runtime.value(of: "gone")?.asList ?? []).map(\.text)
        }
        XCTAssertEqual(gone([("shown", .bool(false))]), ["a", "b", "c"].flatMap { view in (1...6).map { "\(view)\($0)" } })
        XCTAssertEqual(gone([("rows", .list([.int(3)]))]), ["a", "b", "c"].flatMap { view in [1, 2, 4, 5, 6].map { "\(view)\($0)" } })
    }
}
