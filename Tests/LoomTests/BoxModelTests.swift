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
}
