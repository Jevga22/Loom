import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class MeasureCacheTests: XCTestCase {
    final class WordMeasurer: TextMeasurer {
        var calls = 0
        var onText: ((Element, CGFloat) -> Void)?

        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            calls += 1
            onText?(element, maxWidth)
            let size = element.effectiveFont.size ?? 13
            let advance = size / 2
            var lines: CGFloat = 1, line: CGFloat = 0, widest: CGFloat = 0
            for word in element.style.text.split(separator: " ") {
                let w = CGFloat(word.count) * advance
                if line == 0 {
                    line = w
                } else if line + advance + w <= maxWidth {
                    line += advance + w
                } else {
                    widest = max(widest, line)
                    lines += 1
                    line = w
                }
            }
            widest = max(widest, line)
            return CGSize(width: min(widest, maxWidth).rounded(.up), height: lines * (size + 4))
        }

        func imageSize(_ element: Element) -> CGSize { CGSize(width: 20, height: 20) }
    }

    private func frames(_ e: Element, _ out: inout [CGRect]) {
        out.append(e.frame)
        for c in e.children { frames(c, &out) }
    }

    private func freshFrames(_ document: Document, _ state: [String: Value], _ size: CGSize) -> [CGRect] {
        guard let fresh = LoomHeadlessPage.open(document: document, initialState: state, trust: .untrusted) else { XCTFail("Could not open reference page"); return [] }
        LoomHostLayout(measurer: WordMeasurer()).placePage(fresh, in: size)
        var out: [CGRect] = []
        frames(fresh.root, &out)
        return out
    }

    func testElementStaysWithinItsMallocClass() {
        #if canImport(ObjectiveC)
        XCTAssertLessThanOrEqual(class_getInstanceSize(Element.self), 592)
        #endif
    }

    func testTheMostRecentAnswerStaysInline() throws {
        let runtime = try loomRuntime("""
        VStack { Text("one two three four five six") }
        """)
        let engine = LoomHostLayout(measurer: WordMeasurer())
        let stack: Element = runtime.root
        let p1 = CGSize(width: 60, height: CGFloat.infinity)
        let p2 = CGSize(width: 90, height: CGFloat.infinity)
        let p3 = CGSize(width: 120, height: CGFloat.infinity)
        let p4 = CGSize(width: 150, height: CGFloat.infinity)
        let a1 = engine.probe(runtime, stack, p1), a2 = engine.probe(runtime, stack, p2), a3 = engine.probe(runtime, stack, p3)
        XCTAssertNotEqual(a1, a3)
        let measured = engine.measureCount
        XCTAssertEqual(engine.probe(runtime, stack, p1), a1)
        XCTAssertEqual(stack.measuredFor, p1)
        XCTAssertEqual(stack.measured, a1)
        XCTAssertEqual(engine.probe(runtime, stack, p3), a3)
        XCTAssertEqual(stack.measuredFor, p3)
        XCTAssertEqual(engine.probe(runtime, stack, p2), a2)
        XCTAssertEqual(stack.measured, a2)
        XCTAssertEqual(engine.measureCount, measured)
        _ = engine.probe(runtime, stack, p4)
        XCTAssertEqual(stack.measuredFor, p4)
        let afterFourth = engine.measureCount
        XCTAssertEqual(engine.probe(runtime, stack, p2), a2)
        XCTAssertEqual(engine.probe(runtime, stack, p3), a3)
        XCTAssertEqual(engine.measureCount, afterFourth, "the two most recent older answers survive")
        XCTAssertEqual(engine.probe(runtime, stack, p1), a1)
        XCTAssertGreaterThan(engine.measureCount, afterFourth, "the least recent answer was evicted")
    }

    func testInvalidationForgetsEveryEntry() throws {
        let document = try LoomCompiler.compile("""
        state big = false
        state words = "one two three four"
        VStack { Text(words).font(size: big ? 20 : 13) }
        """)
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .untrusted))
        let engine = LoomHostLayout(measurer: WordMeasurer())
        let narrow = CGSize(width: 50, height: 900), wide = CGSize(width: 300, height: 900)
        engine.placePage(runtime, in: narrow)
        engine.placePage(runtime, in: wide)
        let warm = engine.measureCount
        engine.placePage(runtime, in: narrow)
        engine.placePage(runtime, in: wide)
        XCTAssertEqual(engine.measureCount, warm)
        let changes: [(String, Value)] = [("big", .bool(true)), ("words", .string("five six")), ("big", .bool(false))]
        for (name, value) in changes {
            runtime.set(name, value)
            _ = runtime.flush()
            var state: [String: Value] = [:]
            for slot in ["big", "words"] { state[slot] = runtime.value(of: slot) }
            for (i, size) in [narrow, wide, narrow].enumerated() {
                let before = engine.measureCount
                engine.placePage(runtime, in: size)
                if i < 2 {
                    XCTAssertGreaterThan(engine.measureCount, before, "\(name) at \(size.width) after the change")
                } else {
                    XCTAssertEqual(engine.measureCount, before, "\(name) at \(size.width) cached again")
                }
                var a: [CGRect] = []
                frames(runtime.root, &a)
                XCTAssertEqual(a, freshFrames(document, state, size), "\(name) at \(size.width)")
            }
        }
        runtime.root.invalidateSubtreeLayout()
        XCTAssertNil(runtime.root.measuredFor)
        XCTAssertTrue(runtime.root.subtreeNeedsLayout)
        let before = engine.measureCount
        engine.placePage(runtime, in: wide)
        XCTAssertGreaterThan(engine.measureCount, before)
        runtime.invalidateAllLayout()
        runtime.root.forEachInSubtree { XCTAssertNil($0.measuredFor) }
    }

    func testATextIsMeasuredOncePerChangeAtItsWidth() throws {
        let runtime = try loomRuntime("""
        state count = 0
        Text("\\(count)")
        """)
        let measurer = WordMeasurer()
        let engine = LoomHostLayout(measurer: measurer)
        let size = CGSize(width: 400, height: 800)
        engine.placePage(runtime, in: size)
        for n in 1...20 {
            runtime.set("count", .int(n))
            _ = runtime.flush()
            let before = measurer.calls
            engine.placePage(runtime, in: size)
            XCTAssertEqual(measurer.calls - before, 1, "update \(n)")
            XCTAssertEqual(runtime.root.textMeasureWidth, 400)
        }
    }

    func testPlacementMeasuresATextAgainAfterAnyChangeOrAtAnotherWidth() throws {
        let runtime = try loomRuntime("""
        state color = false
        VStack { Text("some words to wrap").foreground(color ? .red : .blue).frame(maxWidth: .infinity) }
        """)
        let measurer = WordMeasurer()
        let engine = LoomHostLayout(measurer: measurer)
        let text = runtime.root.children[0]
        var placed: [CGFloat] = []
        measurer.onText = { e, w in if e === text { placed.append(w) } }
        engine.placePage(runtime, in: CGSize(width: 300, height: 800))
        XCTAssertEqual(placed, [300], "measured once, placed at the measured width")
        placed = []
        engine.placePage(runtime, in: CGSize(width: 40, height: 800))
        XCTAssertEqual(placed, [40])
        placed = []
        engine.placePage(runtime, in: CGSize(width: 300, height: 800))
        XCTAssertEqual(placed, [300], "a cache hit at 300 still asks the measurer for its layout at 300")
        runtime.set("color", .bool(true))
        _ = runtime.flush()
        XCTAssertTrue(text.textMeasureWidth.isNaN, "a mark forgets the measured width")
        text.frame.size.height += 1
        placed = []
        engine.place(runtime, text, CGRect(origin: text.frame.origin, size: CGSize(width: text.frame.width, height: text.frame.height - 1)))
        XCTAssertEqual(placed.count, 1)
    }

    func testAMeasurerThatInvalidatesDuringTheCallLeavesNoWidthBehind() throws {
        let runtime = try loomRuntime("""
        VStack { Text("one two") }
        """)
        let measurer = WordMeasurer()
        let engine = LoomHostLayout(measurer: measurer)
        let text = runtime.root.children[0]
        var invalidate = true
        measurer.onText = { e, _ in
            if invalidate, e === text {
                invalidate = false
                e.invalidateLayout()
            }
        }
        _ = engine.probe(runtime, text, CGSize(width: 200, height: CGFloat.infinity))
        XCTAssertTrue(text.textMeasureWidth.isNaN)
        var nested = true
        measurer.onText = { e, _ in
            if nested, e === text {
                nested = false
                _ = engine.probe(runtime, text, CGSize(width: 10, height: CGFloat.infinity))
            }
        }
        text.invalidateLayout()
        _ = engine.probe(runtime, text, CGSize(width: 200, height: CGFloat.infinity))
        XCTAssertTrue(text.textMeasureWidth.isNaN)
    }
}
