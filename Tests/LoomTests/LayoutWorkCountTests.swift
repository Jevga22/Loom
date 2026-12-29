import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class LayoutWorkCountTests: XCTestCase {
    struct Work: Equatable, CustomStringConvertible {
        var measured = 0
        var texts = 0
        var placed = 0
        var arranged = 0
        var realized = 0

        var description: String { "measured \(measured), texts \(texts), placed \(placed), arranged \(arranged), realized \(realized)" }
    }

    final class Page {
        let runtime: LoomRustSession
        let measurer = RelayoutFuzzTests.Measurer()
        let engine: LoomHostLayout
        var size: CGSize
        var realized = 0

        init(_ source: String, size: CGSize, state: [String: Value] = [:]) throws {
            runtime = LoomRustSession(document: try LoomCompiler.compile(source), initialState: state, trust: .app)
            engine = LoomHostLayout(measurer: measurer)
            self.size = size
            layout()
        }

        var scroll: Element? {
            var found: Element?
            func walk(_ e: Element) {
                if found == nil, e.kind == .scroll { found = e }
                for c in e.children where found == nil { walk(c) }
            }
            walk(runtime.root)
            return found
        }

        func layout() {
            _ = runtime.flush()
            engine.placePage(runtime, in: size, realizedRowsOnly: true)
            for _ in 0..<16 {
                guard realizeWindow() else { break }
                _ = runtime.flush()
                engine.placePage(runtime, in: size, realizedRowsOnly: true)
            }
        }

        func realizeWindow() -> Bool {
            var changed = false
            for fe in runtime.lazyForEaches {
                guard let list = fe.layoutParent, fe.rowCount > 0, fe.rowOffsets.count == fe.rowCount else { continue }
                var offset = list.style.padding.top
                var node = list
                var scroller: Element?
                while let parent = node.layoutParent {
                    offset += node.frame.minY
                    if parent.kind == .scroll { scroller = parent; break }
                    node = parent
                }
                let viewport = scroller?.frame.height ?? size.height
                let top = (scroller?.scrollOffset.y ?? 0) - offset
                if fe.lazyRows?.contains(where: { $0 != nil }) != true {
                    if runtime.realize(fe, row: 0) != nil { changed = true; realized += 1 }
                    continue
                }
                let offsets = fe.rowOffsets
                var a = 0, b = offsets.count
                while a < b {
                    let m = (a + b) / 2
                    if m + 1 < offsets.count && offsets[m + 1] < top - viewport { a = m + 1 } else { b = m }
                }
                var i = a
                while i < offsets.count, offsets[i] <= top + 2 * viewport {
                    if i + 1 == offsets.count || offsets[i + 1] >= top - viewport, fe.lazyRows?[i] == nil, runtime.realize(fe, row: i) != nil {
                        changed = true
                        realized += 1
                    }
                    i += 1
                }
            }
            return changed
        }

        var counts: Work {
            Work(measured: engine.measureCount, texts: measurer.calls, placed: engine.placeCount, arranged: engine.arrangeCount, realized: realized)
        }

        func work(_ event: () -> Void) -> Work {
            let before = counts
            event()
            layout()
            let after = counts
            return Work(measured: after.measured - before.measured, texts: after.texts - before.texts, placed: after.placed - before.placed, arranged: after.arranged - before.arranged, realized: after.realized - before.realized)
        }

        func work(_ events: [() -> Void]) -> Work {
            var total = Work()
            for event in events {
                let w = work(event)
                total.measured += w.measured
                total.texts += w.texts
                total.placed += w.placed
                total.arranged += w.arranged
                total.realized += w.realized
            }
            return total
        }
    }

    static let interrupted = """
    state open = false
    on toggle() { open = !open }
    VStack(align: .leading) {
        VStack(spacing: 4) {
            for i in range(0, 20) {
                Text("Item \\(i)").frame(maxWidth: .infinity)
            }
        }
        .padding(12)
        .frame(width: open ? 360 : 120, height: open ? 600 : 200)
    }
    """

    func testInterruptedToggleWork() throws {
        let page = try Page(LayoutWorkCountTests.interrupted, size: CGSize(width: 400, height: 800))
        let events = (0..<20).map { _ in { _ = page.runtime.handle("toggle") } }
        XCTAssertEqual(page.work(events), Work(measured: 60, texts: 40, placed: 440, arranged: 40, realized: 0))
        let doc = try LoomCompiler.compile(Self.interrupted)
        for open in [true, false] {
            _ = page.work { page.runtime.set("open", .bool(open)) }
            var shot = RelayoutFuzzTests.Shot()
            RelayoutFuzzTests.shot(page.runtime.root, &shot, page.measurer)
            XCTAssertEqual(shot, RelayoutFuzzTests.fresh(doc, ["open": .bool(open)], page.size))
        }
    }

    static let feed = """
    state items = []
    ScrollView {
        VStack(spacing: 0) {
            Text("Header")
            List(spacing: 2) {
                for item in items key item.id {
                    HStack {
                        Text(item.name).lineLimit(1)
                        Spacer()
                        Text(item.body).lineLimit(item.lines)
                    }
                    .padding(horizontal: 10, vertical: 6)
                }
            }
        }
    }
    """

    static func items(_ n: Int, taller: Int = -1, first: Int = 0) -> Value {
        .list((first..<n).map { i in
            .record(["id": .int(i), "name": .string("Item \(i)"), "body": .string(i == taller ? "a much longer body that wraps over a few lines in the row" : "short body \(i % 13)"), "lines": .int(i == taller ? 0 : 1)])
        })
    }

    func lazyListWork(rows: Int) throws -> [Work] {
        let page = try Page(LayoutWorkCountTests.feed, size: CGSize(width: 320, height: 600), state: ["items": LayoutWorkCountTests.items(rows)])
        guard let scroll = page.scroll else { throw XCTSkip("no scroll") }
        var work: [Work] = []
        work.append(page.work { scroll.scrollOffset.y = 1200 })
        work.append(page.work { scroll.scrollOffset.y += 300 })
        work.append(page.work { scroll.scrollOffset.y -= 450 })
        var inserted = LayoutWorkCountTests.items(rows)
        if case .list(var list) = inserted {
            list.insert(.record(["id": .int(-1), "name": .string("New"), "body": .string("new body"), "lines": .int(1)]), at: 0)
            inserted = .list(list)
        }
        work.append(page.work { page.runtime.set("items", inserted) })
        let visible = Int(scroll.scrollOffset.y / 30) + 5
        var taller = LayoutWorkCountTests.items(rows, taller: visible)
        if case .list(var list) = taller {
            list.insert(.record(["id": .int(-1), "name": .string("New"), "body": .string("new body"), "lines": .int(1)]), at: 0)
            taller = .list(list)
        }
        work.append(page.work { page.runtime.set("items", taller) })
        return work
    }

    func testALazyListCostsTheSameAtAHundredAndAHundredThousandRows() throws {
        let small = try lazyListWork(rows: 100)
        let large = try lazyListWork(rows: 100_000)
        XCTAssertEqual(small, large)
        XCTAssertEqual(small, [Work(measured: 155, texts: 76, placed: 156, arranged: 79, realized: 38), Work(measured: 43, texts: 20, placed: 44, arranged: 23, realized: 10), Work(measured: 0, texts: 0, placed: 1, arranged: 0, realized: 0), Work(measured: 3, texts: 0, placed: 90, arranged: 3, realized: 0), Work(measured: 6, texts: 3, placed: 53, arranged: 5, realized: 0)])
    }

    func testNestedTyping() throws {
        let count = 500
        let fields = (0..<count).map { "state field\($0) = \"seed\"" }
        let rows = (0..<count).map { i in
            """
            VStack(spacing: 2, align: .leading) {
                Text("Label \(i)")
                VStack(align: .leading) {
                    Text(field\(i)).fontSize(font).frame(maxWidth: .infinity)
                    if details { Text("Details") }
                }.padding(3)
            }.frame(maxWidth: .infinity)
            """
        }
        let source = (fields + ["state font = 13", "state details = false",
            "ScrollView { VStack(spacing: 4, align: .leading) {"] + rows + ["} }"]).joined(separator: "\n")
        let doc = try LoomCompiler.compile(source)
        let measurer = RelayoutFuzzTests.Measurer()
        let session = LoomLayoutSession(document: doc, measurer: measurer)
        let engine = session.engine
        var state = [String: Value]()
        var viewport = CGSize(width: 320, height: 640)
        var random = RelayoutFuzzTests.Generator(state: 192)
        var edits = [UInt64](), resizes = [UInt64]()
        var work = Work()
        let root = session.layout(in: viewport)
        let verify = ProcessInfo.processInfo.environment["LOOM_LAYOUT_BENCH"] == nil
        for step in 0..<1_000 {
            let field = "field\(random.next(count))"
            let text = String(repeating: "word ", count: 1 + random.next(32))
            state[field] = .string(text)
            session.runtime.set(field, .string(text))
            let before = (engine.measureCount, measurer.calls, engine.placeCount, engine.arrangeCount)
            let start = DispatchTime.now().uptimeNanoseconds
            _ = session.layout(in: viewport)
            edits.append(DispatchTime.now().uptimeNanoseconds - start)
            work.measured += engine.measureCount - before.0
            work.texts += measurer.calls - before.1
            work.placed += engine.placeCount - before.2
            work.arranged += engine.arrangeCount - before.3
            if verify {
                var shot = RelayoutFuzzTests.Shot()
                RelayoutFuzzTests.shot(root, &shot, measurer)
                let fresh = RelayoutFuzzTests.fresh(doc, state, viewport)
                guard shot == fresh else {
                    return XCTFail("edit \(step): \(LayoutWorkFuzzTests.firstDifference(shot, fresh)), stale \(shot.stale.prefix(5))")
                }
            }
            if step % 10 == 9 {
                viewport.width = viewport.width == 320 ? 245 : 320
                let resize = DispatchTime.now().uptimeNanoseconds
                _ = session.layout(in: viewport)
                resizes.append(DispatchTime.now().uptimeNanoseconds - resize)
            }
            if step % 100 == 99 {
                state["font"] = .int(step % 200 == 99 ? 16 : 13)
                state["details"] = .bool(step % 200 == 99)
                for key in ["font", "details"] { session.runtime.set(key, state[key]!) }
                _ = session.layout(in: viewport)
            }
            settle(root)
        }
        print("Nested p95 ns \(edits.sorted()[949]), resize \(resizes.sorted()[94]), \(work)")
        XCTAssertLessThan(work.texts, 4_000)
    }

    func testWrappingMovesCleanFieldsWithoutLayingThemOutAgain() throws {
        let doc = try LoomCompiler.compile("""
        state value = "short"
        state hidden = false
        state font = 12
        ScrollView {
            VStack(spacing: 3) {
                Text(value).fontSize(font).frame(maxWidth: .infinity)
                for i in range(40) {
                    Text("row").frame(maxWidth: .infinity).hidden(hidden && i == 3)
                }
            }
        }
        """)
        let m = RelayoutFuzzTests.Measurer()
        let session = LoomLayoutSession(document: doc, measurer: m)
        var size = CGSize(width: 120, height: 300)
        let root = session.layout(in: size)
        settle(root)
        let text = Value.string("one two three four five six seven eight")
        let calls = m.calls
        let placed = session.engine.placeCount
        session.runtime.set("value", text)
        _ = session.layout(in: size)
        XCTAssertEqual(m.calls - calls, 1)
        XCTAssertLessThan(session.engine.placeCount - placed, 10)
        var state = ["value": text]
        for step in 0..<6 {
            if step == 1 { state["hidden"] = .bool(true) }
            if step == 2 { state["font"] = .int(21) }
            if step == 3 { size.width = 93.5 }
            if step == 4 { state["hidden"] = .bool(false) }
            if step == 5 {
                session.engine.scale = 3
                session.engine.interfaceScale = 1.5
                session.runtime.invalidateAllLayout()
            }
            for (key, value) in state { session.runtime.set(key, value) }
            _ = session.layout(in: size)
            var actual = RelayoutFuzzTests.Shot()
            RelayoutFuzzTests.shot(root, &actual, m)
            let reference = LoomLayoutSession(document: doc, state: state, measurer: RelayoutFuzzTests.Measurer())
            reference.engine.scale = session.engine.scale
            reference.engine.interfaceScale = session.engine.interfaceScale
            var expected = RelayoutFuzzTests.Shot()
            RelayoutFuzzTests.shot(reference.layout(in: size), &expected)
            XCTAssertEqual(actual, expected, "step \(step)")
        }
    }

    func testCachedWidthReusesOnlyUnbrokenText() throws {
        let doc = try LoomCompiler.compile("""
        state value = "short"
        VStack { Text(value).frame(maxWidth: .infinity) }
        """)
        let m = RelayoutFuzzTests.Measurer()
        let session = LoomLayoutSession(document: doc, measurer: m)
        func layout(_ width: CGFloat) {
            _ = session.layout(in: CGSize(width: width, height: 200))
        }
        layout(160)
        layout(80)
        layout(160)
        let calls = m.calls
        layout(80)
        layout(160)
        XCTAssertEqual(m.calls, calls)
        session.runtime.set("value", .string("one two three four five six"))
        layout(80)
        let narrow = session.runtime.root.layoutChildren[0].frame
        layout(160)
        let wide = session.runtime.root.layoutChildren[0].frame
        XCTAssertGreaterThan(narrow.height, wide.height)
        let wrappedCalls = m.calls
        layout(80)
        XCTAssertGreaterThan(m.calls, wrappedCalls)
        XCTAssertEqual(session.runtime.root.layoutChildren[0].frame, narrow)
    }
}
