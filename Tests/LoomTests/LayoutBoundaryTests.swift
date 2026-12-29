import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class LayoutBoundaryTests: XCTestCase {
    final class M: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            let n = CGFloat(element.style.text.utf8.count) * 7
            return n <= maxWidth ? CGSize(width: n, height: 17) : CGSize(width: maxWidth, height: 17 * (n / max(1, maxWidth)).rounded(.up))
        }
        func imageSize(_ element: Element) -> CGSize { CGSize(width: 20, height: 20) }
        func firstBaseline(_ element: Element) -> CGFloat? { element.style.text.contains("!") ? 5 : 13 }
    }

    func testZStackRoundsHorizontalCenterAndSnapsVerticalInsetFromBottom() throws {
        let document = try LoomCompiler.compile("""
        ZStack {
            Rect().frame(width: 81, height: 19).id("label")
            Rect().frame(width: 81, height: 51).id("overflow")
            Rect().frame(width: 81, height: 19).alignSelf(.topLeading).id("leading")
        }.pixelCenter("roundX").frame(width: 300, height: 50)
        """)
        let size = CGSize(width: 300, height: 50)
        let session = LoomLayoutSession(document: document, measurer: M())
        let cases: [(CGFloat, CGFloat, CGFloat)] = [(1, 16, 0), (2, 15.5, -0.5), (1, 16, 0)]
        for (scale, labelY, overflowY) in cases {
            session.engine.scale = scale
            let root = session.layout(in: size)

            XCTAssertEqual(root.layoutDescendant(id: "label")?.frame.origin, CGPoint(x: 110, y: labelY))
            XCTAssertEqual(root.layoutDescendant(id: "overflow")?.frame.origin, CGPoint(x: 110, y: overflowY))
            XCTAssertEqual(root.layoutDescendant(id: "leading")?.frame.origin, .zero)
        }
        let arranged = session.engine.arrangeCount
        _ = session.layout(in: size)
        XCTAssertEqual(session.engine.arrangeCount, arranged)
    }

    func testAlignsOverflowCentresAChildTallerThanItsStack() throws {
        func frames(_ modifier: String) throws -> [String: CGRect] {
            let document = try LoomCompiler.compile("""
            VStack(spacing: 0) {
                ZStack {
                    Text("long text that wraps over a few lines here").frame(maxWidth: 120).id("text")
                }.frame(width: 200, height: 36)\(modifier).id("z")
                ZStack(alignment: .bottom) {
                    Rect().frame(width: 40, height: 64).id("bottom")
                }.frame(width: 200, height: 36)\(modifier)
                HStack(spacing: 0) {
                    Rect().frame(width: 40, height: 50).id("cross")
                }.frame(width: 200, height: 30)\(modifier)
                VStack(spacing: 0) {
                    Rect().frame(width: 40, height: 30).id("first")
                    Rect().frame(width: 40, height: 30)
                }.frame(width: 200, height: 40)\(modifier)
            }.frame(width: 200)
            """)
            let runtime = LoomRustSession(document: document)
            let bytes = document.encoded()
            XCTAssertEqual(try Document(data: bytes).encoded(), bytes)
            LoomHostLayout(measurer: M()).placePage(runtime, in: CGSize(width: 200, height: 400), realizedRowsOnly: true)
            var result: [String: CGRect] = [:]
            for id in ["text", "z", "bottom", "cross", "first"] { result[id] = try XCTUnwrap(runtime.root.layoutDescendant(id: id)).frame }
            return result
        }
        let pinned = try frames("")
        XCTAssertEqual(pinned["text"]?.height, 51)
        XCTAssertEqual(pinned["text"]?.minY, 0)
        XCTAssertEqual(pinned["bottom"]?.minY, 0)
        XCTAssertEqual(pinned["cross"]?.minY, 0)
        XCTAssertEqual(pinned["first"]?.minY, 0)

        let aligned = try frames(".alignsOverflow()")
        XCTAssertEqual(aligned["z"], pinned["z"])
        XCTAssertEqual(aligned["text"]?.minY, -8)
        XCTAssertEqual(aligned["text"]?.height, 51)
        XCTAssertEqual(aligned["bottom"]?.minY, -28)
        XCTAssertEqual(aligned["cross"]?.minY, -10)
        XCTAssertEqual(aligned["first"]?.minY, -10)
    }

    @discardableResult
    private func matches(_ rt: LoomRustSession, _ state: [String: Value], _ size: CGSize, _ message: String = "", line: UInt = #line) -> Bool {
        let fresh = LoomRustSession(document: rt.document, initialState: state)
        LoomHostLayout(measurer: M()).placePage(fresh, in: size, realizedRowsOnly: true)
        var a: [CGRect] = [], b: [CGRect] = []
        frames(rt.root, &a)
        frames(fresh.root, &b)
        XCTAssertEqual(a, b, message, line: line)
        return a == b
    }

    func clear(_ e: Element) {
        e.touched = false
        e.dirty = []
        for c in e.children { clear(c) }
    }

    func testChangingScrollAnchorRepositionsShortContentInTheSameFlush() throws {
        let document = try LoomCompiler.compile("""
        state bottom = false
        ScrollView(anchor: bottom ? .bottom : .top) {
            Rect().frame(width: 50, height: 30)
        }
        """)
        let runtime = LoomRustSession(document: document)
        let engine = LoomHostLayout(measurer: M())
        let scroll = try XCTUnwrap(runtime.root)
        let child = try XCTUnwrap(scroll.layoutChildren.first)
        let size = CGSize(width: 200, height: 100)
        scroll.contentInsetTop = 4
        scroll.contentInsetBottom = 6
        _ = runtime.flush()
        engine.placePage(runtime, in: size, realizedRowsOnly: true)
        XCTAssertEqual(child.frame.minY, 4)
        for bottom in [true, false, true, false] {
            clear(scroll)
            runtime.set("bottom", .bool(bottom))
            XCTAssertTrue(runtime.flush().needsLayout)
            engine.placePage(runtime, in: size, realizedRowsOnly: true)
            XCTAssertEqual(scroll.anchorsBottom, bottom)
            XCTAssertEqual(child.frame.minY, bottom ? 64 : 4)
            XCTAssertEqual(scroll.contentLead, bottom ? 60 : 0)
            XCTAssertEqual(scroll.contentSize.height, bottom ? 100 : 40)
            XCTAssertEqual(scroll.scrollOffset.y, 0)
        }
    }

    func testChangingTransformAnchorStillOnlyRepaints() throws {
        let runtime = try loomRuntime("""
        state bottom = false
        Rect().anchor(bottom ? .bottom : .top).scale(0.8)
        """)
        _ = runtime.flush()
        LoomHostLayout(measurer: M()).placePage(runtime, in: CGSize(width: 200, height: 100), realizedRowsOnly: true)
        clear(runtime.root)
        runtime.set("bottom", .bool(true))
        XCTAssertFalse(runtime.flush().needsLayout)
        XCTAssertTrue(runtime.root.dirty.contains(.paint))
    }

    func testAnInheritedColorChangeRepaintsAGlassWave() throws {
        let runtime = try loomRuntime("""
        state warm = false
        VStack { GlassWave(level: 0.5) }.color(warm ? .red : .blue)
        """, trust: .app)
        _ = runtime.flush()
        let wave = try XCTUnwrap(runtime.root.children.first)
        wave.dirty = []
        runtime.set("warm", .bool(true))
        _ = runtime.flush()
        XCTAssertTrue(wave.dirty.contains(.paint))
    }

    func testUnchangedRowSizeDoesNotRemeasureSiblings() throws {
        let rt = try loomRuntime("""
        state tick = 0
        ScrollView {
            VStack(spacing: 2) {
                for i in range(200) {
                    HStack(spacing: 8) {
                        Text("Row \\(i)")
                        Spacer()
                        if i < 3 { Text("\\(tick % 10) s") }
                    }.padding(h: 12, v: 4)
                }
            }
        }
        """)
        let le = LoomHostLayout(measurer: M())
        let size = CGSize(width: 320, height: 600)
        le.placePage(rt, in: size, realizedRowsOnly: true)
        let vstack = rt.root.children[0]
        let before = vstack.frame
        rt.set("tick", .int(1))
        let r = rt.flush()
        XCTAssertTrue(r.needsLayout)
        XCTAssertNotNil(vstack.measuredFor)
        XCTAssertNotNil(rt.root.measuredFor)
        XCTAssertFalse(vstack.subtreeNeedsLayout)
        let m0 = le.measureCount
        le.placePage(rt, in: size, realizedRowsOnly: true)
        XCTAssertLessThanOrEqual(le.measureCount - m0, 3 * 7)
        XCTAssertEqual(vstack.frame, before)
        XCTAssertTrue(rt.root.touched)
        matches(rt, ["tick": .int(1)], size)
    }

    func touchLikeRendererDetach(_ removed: [Element]) {
        for e in removed {
            e.touched = true
            e.forEachDescendant { $0.touched = true }
        }
    }

    func testRowMovedToAnotherParentInOneFlushLaysOutItsNewAncestors() throws {
        let rt = try loomRuntime("""
        state left = [1, 2, 3]
        state right = [4, 5]
        state tick = 0
        VStack(spacing: 4) {
            VStack(spacing: 2) {
                Text("left")
                for x in left key x { HStack(spacing: 4) { Text("L\\(x)"); Text(tick % 3 == x % 3 ? "\\(tick + x) wide wide" : "\\(tick + x)") } }
            }
            VStack(spacing: 2) {
                Text("right")
                for x in right key x { HStack(spacing: 4) { Text("R\\(x)"); Text(tick % 2 == 0 ? "\\(tick * x)" : "\\(tick * x) and more") } }
            }
        }
        """)
        let le = LoomHostLayout(measurer: M())
        let size = CGSize(width: 260, height: 600)
        le.placePage(rt, in: size, realizedRowsOnly: true)
        let moves: [([Value], [Value])] = [([1, 3], [4, 2, 5]), ([2, 1, 3], [4, 5]), ([3], [1, 4, 2, 5]), ([1, 2, 3], [4, 5]), ([], [3, 2, 1, 4, 5]), ([1, 2, 3], [4, 5])].map { ($0.0.map { .int($0) }, $0.1.map { .int($0) }) }
        for (step, move) in moves.enumerated() {
            rt.set("tick", .int(step * 5 + 1))
            rt.set("left", .list(move.0))
            rt.set("right", .list(move.1))
            rt.set("tick", .int(step * 5 + 2))
            let r = rt.flush()
            touchLikeRendererDetach(r.removed)
            for e in r.changed {
                var p: Element? = e
                while let x = p {
                    XCTAssertTrue(x.touched, "step \(step)")
                    p = x.parent
                }
            }
            if r.needsLayout { le.placePage(rt, in: size, realizedRowsOnly: true) }
            clear(rt.root)
            touchLikeRendererDetach(r.removed)
            rt.set("tick", .int(step * 5 + 3))
            let r2 = rt.flush()
            if r2.needsLayout { le.placePage(rt, in: size, realizedRowsOnly: true) }
            matches(rt, ["left": .list(move.0), "right": .list(move.1), "tick": .int(step * 5 + 3)], size, "step \(step)")
            clear(rt.root)
        }
    }

    func testLazyRowUnrealizedAndRealizedAgainInOneFlushLaysOut() throws {
        let rt = try loomRuntime("""
        state tick = 0
        ScrollView {
            List {
                for i in range(50) {
                    VStack(spacing: 2) {
                        Text("Row \\(i)")
                        Text(tick % 2 == 0 ? "\\(tick + i)" : "\\(tick + i) is longer than the row is wide by a lot of words")
                    }
                }
            }
        }
        """)
        let fe = try XCTUnwrap(rt.lazyForEaches.first)
        for i in 0..<10 { rt.realize(fe, row: i) }
        _ = rt.flush()
        let le = LoomHostLayout(measurer: M())
        let size = CGSize(width: 200, height: 400)
        le.placePage(rt, in: size, realizedRowsOnly: true)
        clear(rt.root)
        for step in 1...6 {
            rt.set("tick", .int(step))
            let r0 = rt.flush()
            if r0.needsLayout { le.placePage(rt, in: size, realizedRowsOnly: true) }
            rt.unrealize(fe, row: step)
            rt.set("tick", .int(step * 3))
            rt.realize(fe, row: step)
            let r = rt.flush()
            touchLikeRendererDetach(r.removed + r0.removed)
            if r.needsLayout { le.placePage(rt, in: size, realizedRowsOnly: true) }
            let group = try XCTUnwrap(fe.lazyRows?[step] ?? nil)
            XCTAssertTrue(group.parent === fe)
            let row = group.kind.isTransparent ? try XCTUnwrap(group.layoutChildren.first) : group
            for c in row.layoutChildren + [row] { XCTAssertNotNil(c.measuredFor, "step \(step)") ; XCTAssertFalse(c.subtreeNeedsLayout || c.needsLayout, "step \(step)") }
            var p: Element? = row
            while let x = p, !x.kind.isTransparent {
                XCTAssertNotNil(x.measuredFor, "step \(step)")
                p = x.parent
            }
            let text = row.layoutChildren[1]
            XCTAssertEqual(text.frame.height, M().measureText(text, maxWidth: size.width).height, "step \(step)")
            XCTAssertEqual(row.frame.height, row.layoutChildren[0].frame.height + 2 + text.frame.height, "step \(step)")
            clear(rt.root)
        }
    }

    func testSameSizeTextInAnHStackDoesNotRemeasureItsRow() throws {
        let rt = try loomRuntime("""
        state tick = 0
        VStack(spacing: 2) {
            for i in range(100) {
                HStack(spacing: 8) {
                    Text("Row \\(i)")
                    Spacer()
                    Text("\\(tick % 10) s")
                }.padding(h: 12, v: 4)
            }
        }
        """)
        let le = LoomHostLayout(measurer: M())
        let size = CGSize(width: 320, height: 3000)
        le.placePage(rt, in: size, realizedRowsOnly: true)
        let row = rt.root.layoutChildren[0]
        let text = row.layoutChildren[2]
        let rowFrame = row.frame, textFrame = text.frame
        rt.set("tick", .int(1))
        let r = rt.flush()
        XCTAssertNotNil(row.measuredFor)
        XCTAssertTrue(row.touched)
        let m0 = le.measureCount
        if r.needsLayout { le.placePage(rt, in: size, realizedRowsOnly: true) }
        XCTAssertEqual(le.measureCount - m0, 100)
        XCTAssertEqual(row.frame, rowFrame)
        XCTAssertEqual(text.frame, textFrame)
        XCTAssertEqual(text.style.text, "1 s")
        XCTAssertFalse(text.needsLayout || text.subtreeNeedsLayout || row.subtreeNeedsLayout)
    }

    func testSameSizeTextInAZStackDoesNotRemeasureItsRow() throws {
        let rt = try loomRuntime("""
        state tick = 0
        VStack(spacing: 2) {
            for i in range(100) {
                HStack(spacing: 8) {
                    ZStack(alignment: .topTrailing) {
                        Circle().frame(width: 36, height: 36)
                        Text("\\((tick + i) % 10)").padding(h: 4)
                    }
                    Text("Contact \\(i)")
                    Spacer()
                }.padding(h: 12, v: 4)
            }
        }
        """)
        let le = LoomHostLayout(measurer: M())
        let size = CGSize(width: 320, height: 6000)
        le.placePage(rt, in: size, realizedRowsOnly: true)
        let row = rt.root.layoutChildren[0]
        let badge = row.layoutChildren[0]
        let text = badge.layoutChildren[1]
        let rowFrame = row.frame, badgeFrame = badge.frame, textFrame = text.frame
        XCTAssertEqual(badge.measuredFor?.width, CGFloat.infinity)
        rt.set("tick", .int(1))
        let r = rt.flush()
        XCTAssertNotNil(row.measuredFor)
        XCTAssertNotNil(badge.measuredFor)
        XCTAssertTrue(row.touched && badge.touched)
        let m0 = le.measureCount
        if r.needsLayout { le.placePage(rt, in: size, realizedRowsOnly: true) }
        XCTAssertEqual(le.measureCount - m0, 100)
        XCTAssertEqual(row.frame, rowFrame)
        XCTAssertEqual(badge.frame, badgeFrame)
        XCTAssertEqual(text.frame, textFrame)
        XCTAssertEqual(text.style.text, "1")
        XCTAssertFalse(text.needsLayout || text.subtreeNeedsLayout || badge.subtreeNeedsLayout || row.subtreeNeedsLayout)
    }

    func testRemovedLazyListLeavesTheRegistryAndIsFreed() throws {
        let rt = try loomRuntime("""
        state show = true
        VStack {
            if show {
                List {
                    for i in range(20) { Text("row \\(i)") }
                }
            }
        }
        """)
        weak var list: Element?
        weak var visible: Element?
        weak var retired: Element?
        do {
            let fe = try XCTUnwrap(rt.lazyForEaches.first)
            list = fe
            visible = rt.realize(fe, row: 0)
            retired = try XCTUnwrap(rt.realize(fe, row: 1))
            rt.unrealize(fe, row: 1)
        }
        _ = rt.flush()
        XCTAssertNotNil(visible)
        XCTAssertNil(list?.lazyRows?[1] ?? nil)
        rt.set("show", .bool(false))
        _ = rt.flush()
        XCTAssertTrue(rt.lazyForEaches.isEmpty)
        XCTAssertNil(list)
        XCTAssertNil(visible)
        XCTAssertNil(retired)
        rt.set("show", .bool(true))
        _ = rt.flush()
        XCTAssertEqual(rt.lazyForEaches.count, 1)
    }
}
