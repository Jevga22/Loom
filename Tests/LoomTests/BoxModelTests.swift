import XCTest
@testable import LoomCore
@testable import LoomCompiler

final class BaselineMeasurer: TextMeasurer {
    var baselineReads: [String: Int] = [:]

    func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
        let size = CGFloat(element.effectiveFont.size ?? 10)
        return CGSize(width: CGFloat(element.style.text.count) * size / 2, height: size * 1.25)
    }
    func imageSize(_ element: Element) -> CGSize { CGSize(width: 20, height: 20) }
    func firstBaseline(_ element: Element) -> CGFloat? {
        baselineReads[element.style.id, default: 0] += 1
        return CGFloat(element.effectiveFont.size ?? 10)
    }
}

final class BoxModelTests: XCTestCase {
    private func layout(_ source: String, _ size: CGSize, measurer: TextMeasurer = FixedMeasurer()) throws -> Element {
        let rt = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile(source), trust: .untrusted))
        _ = rt.flush()
        LoomHostLayout(measurer: measurer).placePage(rt, in: size)
        return rt.root
    }

    private func find(_ root: Element, _ id: String) -> Element { (root.style.id == id ? root : root.descendant(id: id))! }

    func testLaterPaddingAndMarginSidesSurviveAChangeOfTheEarlierValue() throws {
        let chains = [
            ".padding(compact ? 6 : 12).padding(top: 0)",
            ".padding(h: compact ? 6 : 12).padding(leading: 2)",
            ".padding(top: compact ? 6 : 12).padding(3)",
            ".padding(compact ? 6 : 12).padding(bottom: compact ? 1 : 2)",
            ".margin(compact ? 6 : 12).margin(bottom: 1)",
            ".margin(leading: compact ? 6 : 12).margin(h: 4)"
        ]
        for chain in chains {
            let document = try LoomCompiler.compile("state compact = false\nVStack { Text(\"Title\")\(chain).id(\"title\") }")
            let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .untrusted))
            for compact in [true, false] {
                runtime.set("compact", .bool(compact))
                _ = runtime.flush()
                let fresh = try XCTUnwrap(LoomHeadlessPage.open(document: document, initialState: ["compact": .bool(compact)], trust: .untrusted))
                let updated = find(runtime.root, "title").style, expected = find(fresh.root, "title").style
                XCTAssertEqual(updated.padding, expected.padding, "\(chain) compact \(compact)")
                XCTAssertEqual(updated.margin, expected.margin, "\(chain) compact \(compact)")
            }
        }
    }

    func testModifiersOfAGroupFollowTheState() throws {
        let rt = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile("""
        state open = false
        state log = []
        component Details() { Group { Text("One"); Text("Two") } }
        VStack {
            Group { Text("Direct").id("text") }.hidden(!open).color(open ? "#FF0000" : "#0000FF").id("direct").onChange(of: open) { log.append(newValue) }
            Details().hidden(!open).id("component")
            for row in [1, 2] key row { Group { Text("Row") }.hidden(open == (row == 1)).id("row-\\(row)") }
        }
        """), trust: .untrusted))
        _ = rt.flush()
        for open in [false, true, false] {
            rt.set("open", .bool(open))
            _ = rt.flush()
            XCTAssertEqual(find(rt.root, "direct").style.hidden, !open)
            XCTAssertEqual(find(rt.root, "component").style.hidden, !open)
            XCTAssertEqual(find(rt.root, "row-1").style.hidden, open)
            XCTAssertEqual(find(rt.root, "row-2").style.hidden, !open)
            XCTAssertEqual(find(rt.root, "text").effectiveForeground, ColorRef(.string(open ? "#FF0000" : "#0000FF")))
        }
        XCTAssertEqual(rt.value(of: "log"), .list([.bool(true), .bool(false)]))
    }

    func testPercentBeforeNonBreakingSpace() throws {
        let doc = try LoomCompiler.compile("state width = 50%\u{a0}\nText(str(17%\u{a0}5))")
        XCTAssertEqual(doc.state[0].initial, .string("50%"))
        XCTAssertEqual(try XCTUnwrap(LoomHeadlessPage.open(document: doc, trust: .untrusted)).root.style.text, "2")
    }

    func testPercentIsNotModulo() throws {
        let doc = try LoomCompiler.compile("state a = 7\nstate b = 50%\nText(\"\\(a % 4) \\(a %4)\").frame(width: 10%)")
        XCTAssertEqual(doc.state[1].initial, .string("50%"))
        let rt = try XCTUnwrap(LoomHeadlessPage.open(document: doc, trust: .untrusted))
        _ = rt.flush()
        XCTAssertEqual(rt.root.style.text, "3 3")
        XCTAssertEqual(rt.root.style.widthPercent ?? 0, 0.1, accuracy: 0.0001)
    }

    func testPercentLiteralsIgnoreCommentsBeforeTheDelimiter() throws {
        let root = try layout("""
        state proportion = 50% // Half the parent width.
        ZStack {
            Rect().frame(width: proportion, height: 20).id("half")
            Rect().frame(width: 25% /* One quarter. */ /* Of the parent. */, height: 20).id("quarter")
            Text(str(17% /* The right operand follows
             this block comment. */ 5)).id("remainder")
        }.frame(width: 200, height: 80)
        """, CGSize(width: 200, height: 80))
        XCTAssertEqual(find(root, "half").frame.width, 100)
        XCTAssertEqual(find(root, "quarter").frame.width, 50)
        XCTAssertEqual(find(root, "remainder").style.text, "2")
    }

    func testFirstBaselineAlignment() throws {
        let root = try layout("""
        HStack(spacing: 4, alignment: .firstBaseline) {
            Text("12").font(size: 24).id("big")
            Text("/ mo").font(size: 12).id("small")
            Rect().frame(width: 8, height: 8).id("box")
        }.id("row")
        """, CGSize(width: 300, height: 100), measurer: BaselineMeasurer())
        let big = find(root, "big"), small = find(root, "small"), box = find(root, "box")
        XCTAssertEqual(big.frame.minY + 24, small.frame.minY + 12)
        XCTAssertEqual(box.frame.maxY, big.frame.minY + 24)
        XCTAssertEqual(find(root, "row").layoutChildren.map { $0.frame.minY }.min(), 0)
    }

    func testBaselineIgnoresAChildWithItsOwnAlignment() throws {
        let root = try layout("""
        HStack(alignment: .firstBaseline) {
            HStack(alignment: .firstBaseline) {
                Rect().frame(width: 40, height: 40).alignSelf(.top)
                Text("Ann").font(size: 14).id("name")
            }.id("row")
            Text("12:00").font(size: 10).id("time")
        }
        """, CGSize(width: 320, height: 100), measurer: BaselineMeasurer())
        XCTAssertEqual(find(root, "row").frame.minY, 0)
        XCTAssertEqual(find(root, "name").frame.minY, 0)
        XCTAssertEqual(find(root, "time").frame.minY, 4)
    }

    func testNestedBaselineUsesTheWidthAllocatedToAGrowingRow() throws {
        let runtime = try loomRuntime("""
        state width = 200
        HStack(spacing: 0, alignment: .firstBaseline) {
            HStack(spacing: 0, alignment: .firstBaseline) {
                HStack(spacing: 0, alignment: .firstBaseline) {
                    Text("A").font(size: 12).id("inner")
                    Rect().frame(width: "50%").aspect(1).id("marker")
                }.frame(width: 40).grow(1).id("growing")
            }.frame(width: width).id("middle")
            Text("B").font(size: 12).id("outer")
        }
        """)
        let engine = LoomHostLayout(measurer: BaselineMeasurer())
        for width in [200, 80, 120, 40, 250, 200] {
            runtime.set("width", .int(width))
            _ = runtime.flush()
            let root = try XCTUnwrap(runtime.root)
            engine.placePage(runtime, in: CGSize(width: 320, height: 160))
            let row = find(root, "growing")
            let top = find(root, "middle").frame.minY + row.frame.minY
            XCTAssertEqual(row.frame.width, CGFloat(width))
            XCTAssertEqual(find(root, "marker").frame.height, CGFloat(width) / 2)
            XCTAssertEqual(top + find(root, "inner").frame.minY, find(root, "outer").frame.minY)
            settle(root)
        }
    }

    func testDoublingNestedFlexibleRowsKeepsBaselineWorkBounded() throws {
        func measurements(depth: Int) throws -> Int {
            var row = "Text(\"A\").font(size: 12)"
            for _ in 0..<depth {
                row = """
                HStack(spacing: 0, alignment: .firstBaseline) {
                    \(row)
                    Rect().frame(width: "50%").aspect(1)
                }.frame(width: 40).grow(1)
                """
            }
            let source = """
            HStack(spacing: 0, alignment: .firstBaseline) {
                \(row)
                Text("B").font(size: 12)
            }
            """
            let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile(source), trust: .untrusted))
            _ = runtime.flush()
            let engine = LoomHostLayout(measurer: BaselineMeasurer())
            for width in [320, 180, 320] {
                engine.placePage(runtime, in: CGSize(width: width, height: 160))
            }
            return engine.measureCount
        }
        let shallow = try measurements(depth: 6)
        XCTAssertLessThanOrEqual(try measurements(depth: 12), 4 * shallow)
    }

    func testNestedBaselineMeasuresBothLabelsEquallyOften() throws {
        for unitSize in [12, 26] {
            let measurer = BaselineMeasurer()
            let root = try layout("""
            HStack(spacing: 4, alignment: .firstBaseline) {
                HStack(spacing: 2, alignment: .firstBaseline) {
                    Text("USD").font(size: \(unitSize)).id("unit")
                    Text("42").font(size: 24).id("price")
                }.padding(top: 3).id("amount")
                Text("per seat").font(size: 14).id("period")
            }
            """, CGSize(width: 320, height: 100), measurer: measurer)
            let amount = find(root, "amount")
            let baseline = find(root, "period").frame.minY + 14
            XCTAssertEqual(amount.frame.minY + find(root, "unit").frame.minY + CGFloat(unitSize), baseline)
            XCTAssertEqual(amount.frame.minY + find(root, "price").frame.minY + 24, baseline)
            XCTAssertGreaterThan(measurer.baselineReads["price", default: 0], 0)
            XCTAssertEqual(measurer.baselineReads["unit"], measurer.baselineReads["price"])
        }
    }

    func testNestedBaselineKeepsTheHeightFallbackForMissingBaselines() throws {
        let root = try layout("""
        HStack(alignment: .firstBaseline) {
            HStack(alignment: .firstBaseline) {
                Rect().frame(width: 8, height: 8)
                Text("42").font(size: 24)
            }.id("amount")
            HStack(alignment: .firstBaseline) {
                Text("USD").font(size: 12)
                Rect().frame(width: 8, height: 32).id("marker")
            }.id("status")
            Text("per seat").font(size: 14).id("period")
        }
        """, CGSize(width: 320, height: 100), measurer: BaselineMeasurer())
        let baseline = find(root, "period").frame.minY + 14
        XCTAssertEqual(find(root, "amount").frame.maxY, baseline)
        XCTAssertEqual(find(root, "status").frame.minY + find(root, "marker").frame.maxY, baseline)
    }

    func testBaselineThroughAVStack() throws {
        let root = try layout("""
        HStack(spacing: 0, alignment: .firstBaseline) {
            VStack(spacing: 0) { Text("A").font(size: 20).id("a"); Text("sub").font(size: 10) }.padding(top: 4)
            Text("b").font(size: 10).id("b")
        }
        """, CGSize(width: 300, height: 100), measurer: BaselineMeasurer())
        XCTAssertEqual(find(root, "a").frame.minY + 20, find(root, "b").frame.minY + 10)
    }

    func testBaselineThroughNestedStacksFollowsTheFirstChildsAlignSelf() throws {
        for container in ["HStack", "ZStack"] {
            let root = try layout("""
            HStack(spacing: 0, alignment: .firstBaseline) {
                \(container)(spacing: 0) {
                    Text("A").font(size: 20).alignSelf(.top).id("a")
                    Rect().frame(width: 10, height: 60)
                }.id("inner")
                Text("b").font(size: 10).id("b")
            }
            """, CGSize(width: 300, height: 100), measurer: BaselineMeasurer())
            XCTAssertEqual(find(root, "a").frame.minY, 0, container)
            XCTAssertEqual(find(root, "inner").frame.minY + 20, find(root, "b").frame.minY + 10, container)
        }
    }

    func testBaselineThroughAVStackFollowsItsJustification() throws {
        for justify in ["center", "end", "start"] {
            let root = try layout("""
            HStack(spacing: 0, alignment: .firstBaseline) {
                VStack(spacing: 0) { Text("A").font(size: 20).id("a") }.justify(.\(justify)).frame(height: 60).id("column")
                Text("b").font(size: 10).id("b")
            }
            """, CGSize(width: 300, height: 100), measurer: BaselineMeasurer())
            XCTAssertEqual(find(root, "column").frame.minY + find(root, "a").frame.minY + 20, find(root, "b").frame.minY + 10, justify)
        }
    }

    func testViewsThatSpanABaselineRowDoNotMoveItsText() throws {
        let row = """
        Text("12").font(size: 20).id("number")
        Divider().id("divider")
        Text("members").font(size: 10).id("label")
        Rect().frame(width: 3).fillHeight().id("bar")
        Rect().frame(width: 3).id("line")
        """
        let nested = """
        HStack(alignment: .firstBaseline) {
            HStack(alignment: .firstBaseline) { Rect().frame(width: 3).fillHeight(); \(row) }.id("row")
            Text("online").font(size: 20).id("outer")
        }
        """
        for rows in ["HStack(alignment: .firstBaseline) { \(row) }.id(\"row\")", nested] {
            let root = try layout("VStack(alignment: .leading) { \(rows) }", CGSize(width: 400, height: 100), measurer: BaselineMeasurer())
            XCTAssertEqual(find(root, "row").frame.height, 25, rows)
            XCTAssertEqual(find(root, "number").frame.minY, 0, rows)
            XCTAssertEqual(find(root, "label").frame.minY, 10, rows)
            for id in ["divider", "bar", "line"] {
                XCTAssertEqual(find(root, id).frame.minY, 0, "\(id) \(rows)")
                XCTAssertEqual(find(root, id).frame.height, 25, "\(id) \(rows)")
            }
        }
        let root = try layout("VStack { \(nested) }", CGSize(width: 400, height: 100), measurer: BaselineMeasurer())
        XCTAssertEqual(find(root, "row").frame.minY, 0)
        XCTAssertEqual(find(root, "outer").frame.minY, 0)
    }

    func testLineHeightInheritsLikeFont() throws {
        let rt = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile("VStack { Text(\"a\").id(\"a\"); Text(\"b\").lineHeight(points: 20).id(\"b\") }.font(size: 14).lineHeight(1.3)"), trust: .untrusted))
        _ = rt.flush()
        var a: Element?, b: Element?
        rt.root.forEachDescendant { if $0.style.id == "a" { a = $0 } else if $0.style.id == "b" { b = $0 } }
        XCTAssertEqual(a?.effectiveFont.lineHeightMultiple ?? 0, 1.3, accuracy: 0.001)
        XCTAssertEqual(a?.effectiveFont.lineHeight(pointSize: 14) ?? 0, 18.2, accuracy: 0.01)
        XCTAssertEqual(b?.effectiveFont.lineHeightPoints, 20)
        XCTAssertNil(b?.effectiveFont.lineHeightMultiple)
        XCTAssertEqual(MemoryLayout<FontSpec>.size, 53)
    }

    func testChangingAnInheritedLineHeightLaysOutTheTextAgain() throws {
        final class LineMeasurer: TextMeasurer {
            func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
                CGSize(width: 40, height: element.effectiveFont.lineHeight(pointSize: 10) ?? 12)
            }
            func imageSize(_ element: Element) -> CGSize { .zero }
        }
        for modifier in ["lineHeight(loose ? 2 : 1)", "lineHeight(points: loose ? 20 : 10)"] {
            let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile("""
            state loose = false
            VStack(spacing: 0) { HStack { Text("Note").id("note") } }.\(modifier)
            """), trust: .untrusted))
            let engine = LoomHostLayout(measurer: LineMeasurer())
            for (loose, height) in [(false, 10), (true, 20), (false, 10)] as [(Bool, CGFloat)] {
                runtime.set("loose", .bool(loose))
                _ = runtime.flush()
                engine.placePage(runtime, in: CGSize(width: 200, height: 200))
                XCTAssertEqual(find(runtime.root, "note").frame.height, height, "\(modifier) loose \(loose)")
            }
        }
    }

    func testAspectHeightFollowsTheLimitedWidth() throws {
        let root = try layout("""
        VStack(spacing: 0) {
            Rect().frame(width: "100%", maxWidth: 200).aspect(2).id("capped")
            Rect().frame(width: 40, minWidth: 100).aspect(2).id("raised")
        }
        """, CGSize(width: 400, height: CGFloat.infinity))
        XCTAssertEqual(find(root, "capped").frame.size, CGSize(width: 200, height: 100))
        XCTAssertEqual(find(root, "raised").frame.size, CGSize(width: 100, height: 50))
    }

    func testAspectWidthFollowsTheLimitedHeight() throws {
        let root = try layout("""
        HStack(spacing: 0) {
            Rect().frame(height: "100%", maxHeight: 50).aspect(2).id("capped")
            Rect().frame(height: 40, minHeight: 60).aspect(2).id("raised")
        }
        """, CGSize(width: 400, height: 200))
        XCTAssertEqual(find(root, "capped").frame.size, CGSize(width: 100, height: 50))
        XCTAssertEqual(find(root, "raised").frame.size, CGSize(width: 120, height: 60))
    }

    func testMinimumWidthWrapsTheContentAtThatWidth() throws {
        let label = "Text(\"aaaaaaaaaaaaaaaa\").frame(minWidth: 140).id(\"label\")"
        for parent in ["VStack(spacing: 0, alignment: .leading)", "ZStack", "ScrollView", "Wrap"] {
            let root = try layout("\(parent) { \(label) }", CGSize(width: 70, height: 100))
            XCTAssertEqual(find(root, "label").frame.size, CGSize(width: 140, height: 16), parent)
        }
        let value = "Text(\"bbbbbbbbbbbbbbbbbbbb\")"
        for siblings in ["Rect().frame(width: 100, height: 10)", value, "\(value); \(value)"] {
            let root = try layout("HStack(spacing: 0, alignment: .top) { \(label); \(siblings) }", CGSize(width: 200, height: CGFloat.infinity))
            XCTAssertEqual(find(root, "label").frame.size, CGSize(width: 140, height: 16), siblings)
        }
    }

    func testTextPlacedBelowItsMinimumWidthKeepsAllItsLines() throws {
        let label = "Text(\"aaaaaaaaaaaaaaaa\").frame(minWidth: 140).id(\"label\")"
        for source in ["List { \(label) }", "Grid(columns: 1) { \(label) }", "ViewThatFits { \(label) }",
                       "VStack(alignment: .stretch) { \(label) }", "VStack { \(label).fillWidth() }", "ZStack { \(label).fillWidth() }"] {
            let root = try layout(source, CGSize(width: 70, height: CGFloat.infinity))
            XCTAssertEqual(find(root, "label").frame.size, CGSize(width: 70, height: 32), source)
        }
    }

    func testAspectOfAShapeDoesNotDependOnTheOfferedHeight() throws {
        let root = try layout("""
        VStack(spacing: 0) {
            ZStack(alignment: .top) {
                Rect().fillWidth().aspect(2).id("cover")
                Rect().aspect(4).id("banner")
            }.frame(height: 300)
            HStack(spacing: 0) {
                Rect().grow().aspect(2).id("preview")
                Rect().frame(height: 150).grow()
            }
            VStack(spacing: 0) { Rect().grow().aspect(2).id("rest") }.frame(height: 40)
            ZStack { Rect().fillWidth().fillHeight().aspect(2).id("filled") }.frame(height: 30)
            LazyGrid(columns: 4, spacing: 0, cellHeight: 50) { Rect().aspect(1).id("cell") }
        }
        """, CGSize(width: 400, height: CGFloat.infinity))
        XCTAssertEqual(find(root, "cover").frame, CGRect(x: 0, y: 0, width: 400, height: 200))
        XCTAssertEqual(find(root, "banner").frame, CGRect(x: 0, y: 0, width: 400, height: 100))
        XCTAssertEqual(find(root, "preview").frame, CGRect(x: 0, y: 25, width: 200, height: 100))
        XCTAssertEqual(find(root, "rest").frame.size, CGSize(width: 400, height: 40))
        XCTAssertEqual(find(root, "filled").frame.size, CGSize(width: 400, height: 30))
        XCTAssertEqual(find(root, "cell").frame.size, CGSize(width: 100, height: 50))
    }

    func testBoxPropertiesCompile() throws {
        let doc = try LoomCompiler.compile("""
        VStack {
            Rect().cornerRadius(topLeading: 6, topTrailing: 6)
            Rect().cornerRadius(18).cornerRadius(bottomTrailing: 4)
            Text("q").border(.blue, leading: 4)
            Text("r").border(bottom: 1)
            Rect().border(.separator, 1, dash: [4, 2])
        }
        """)
        let props = doc.nodes.flatMap { $0.props.map(\.key) }
        XCTAssertEqual(props.filter { $0 == .corners }.count, 2)
        XCTAssertEqual(props.filter { $0 == .borderSides }.count, 2)
        XCTAssertTrue(props.contains(.dash))
        XCTAssertThrowsError(try LoomCompiler.compile("Rect().cornerRadius(top: 4)"))
    }

    func testOldDocumentsLayOutTheSame() throws {
        let source = "VStack(spacing: 6) { HStack { Text(\"a\"); Spacer(); Text(\"bb\") }.padding(8); Rect().frame(height: 10) }"
        let root = try layout(source, CGSize(width: 200, height: CGFloat.infinity))
        XCTAssertEqual(root.frame.height, 48)
        XCTAssertNil(root.style.layoutBox)
    }


    func testAspectRatioWithFillHeightComputesWidthFromHeight() throws {
        let root = try layout("""
        HStack(spacing: 0) {
            Rect().fillHeight().aspect(2).id("wide")
        }.frame(width: 200, height: 60)
        """, CGSize(width: 200, height: 60))
        XCTAssertEqual(find(root, "wide").frame, CGRect(x: 40, y: 0, width: 120, height: 60))
    }
}
