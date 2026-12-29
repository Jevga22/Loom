import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class FieldDependencyTests: XCTestCase {
    private func element(_ rt: LoomRustSession, _ id: String) -> Element? { rt.root.descendant(id: id) }

    func testLinkLeavesIndependentExpressionsAloneAndFindsALastCaller() {
        let leaves = (0..<96).map { Expr(code: [.slot(Int32($0)), .field("value")]) }
        var expressions: [Expr] = []
        Expr.link(&expressions)
        XCTAssertTrue(expressions.isEmpty)
        expressions = leaves
        Expr.link(&expressions)
        XCTAssertEqual(expressions, leaves)
        expressions.append(Expr(code: [.apply(95, 0), .apply(0, 0), .binary(.add)]))
        Expr.link(&expressions)
        XCTAssertEqual(expressions.dropLast(), leaves[...])
        XCTAssertEqual(expressions.last?.fieldDeps, [SlotField(slot: 95, name: "value"), SlotField(slot: 0, name: "value")])
    }

    func testSharedCallersKeepSeparateCaptureBoundsAndFieldOrderAfterDecode() throws {
        let document = Document(
            state: (0..<70).map { StateSlot(name: "s\($0)", initial: .null) },
            exprs: [
                Expr(code: [.slot(0), .each(.map, 4, 2)]),
                Expr(code: [.slot(1), .each(.map, 4, 3)]),
                Expr(code: [.apply(4, 0), .apply(3, 0), .binary(.add)]),
                Expr(code: [.slot(67), .field("title"), .local(2), .binary(.add)]),
                Expr(code: [.slot(8), .field("values"), .each(.map, 3, 4)]),
                Expr(code: [.apply(3, 0), .apply(4, 0), .binary(.add)])
            ],
            nodes: [Node(kind: .spacer)]
        )
        let decoded = try Document(data: document.encoded())
        XCTAssertEqual(document, decoded)
        var expressions = decoded.exprs
        XCTAssertEqual(expressions.map(\.usesLocals), [false, true, false, true, true, false])
        XCTAssertEqual(expressions[0].wholeDeps, SlotSet(0))
        XCTAssertEqual(expressions[1].wholeDeps, SlotSet(1))
        let values = SlotField(slot: 8, name: "values")
        let title = SlotField(slot: 67, name: "title")
        XCTAssertEqual(expressions[0].fieldDeps, [values, title])
        XCTAssertEqual(expressions[1].fieldDeps, [values, title])
        XCTAssertEqual(expressions[2].fieldDeps, [values, title])
        XCTAssertEqual(expressions[5].fieldDeps, [title, values])
        Expr.link(&expressions)
        XCTAssertEqual(expressions, decoded.exprs)
    }

    func testOrderedCallsIncludeLaterLeavesAndKeepFieldOrder() {
        var exprs = [
            Expr(code: [.slot(0), .field("tax"), .apply(2, 0), .binary(.add)]),
            Expr(code: [.slot(1), .field("amount"), .apply(0, 0), .binary(.add)]),
            Expr(code: [.slot(0), .field("amount"), .slot(0), .field("tax"), .binary(.add)])
        ]
        Expr.link(&exprs)
        XCTAssertEqual(exprs[1].fieldDeps, [
            SlotField(slot: 1, name: "amount"),
            SlotField(slot: 0, name: "tax"),
            SlotField(slot: 0, name: "amount")
        ])
        XCTAssertTrue(exprs[1].wholeDeps.isEmpty)
        let linked = exprs
        Expr.link(&exprs)
        XCTAssertEqual(exprs, linked)
    }

    func testForwardCallsPropagateFieldsAndCapturedLocalsAcrossPasses() {
        var exprs = [
            Expr(code: [.slot(0), .each(.map, 1, 1)]),
            Expr(code: [.slot(1), .each(.map, 2, 3)]),
            Expr(code: [.local(0), .slot(65), .field("price"), .binary(.add)])
        ]
        Expr.link(&exprs)
        XCTAssertTrue(exprs[0].usesLocals)
        XCTAssertTrue(exprs[0].wholeDeps.contains(1))
        XCTAssertTrue(exprs[0].deps.contains(65))
        XCTAssertEqual(exprs[0].fieldDeps, [SlotField(slot: 65, name: "price")])
    }

    func testMutualCallsPropagateFieldsAroundTheCycle() {
        var exprs = (0..<3).map { i in
            Expr(code: [.slot(Int32(i)), .field("value"), .apply(Int32((i + 1) % 3), 0), .binary(.add)])
        }
        Expr.link(&exprs)
        XCTAssertEqual(exprs.map { $0.fieldDeps.map(\.slot) }, [[0, 1, 2], [1, 2, 0], [2, 0, 1]])
    }

    func testAnExpressionGetsOnlyTheSlotsItReads() {
        var exprs = [
            Expr(code: [.slot(2), .jumpIfFalse(4), .slot(70), .jump(5), .apply(1, 0)]),
            Expr(code: [.slot(130), .each(.map, 2, 0)]),
            Expr(code: [.slot(5), .local(0), .binary(.add)]),
            Expr(code: [.push(.int(1))])
        ]
        Expr.link(&exprs)
        let slots = (0..<140).map { $0 == 130 ? Value.list([.int(1), .int(2)]) : .int($0 == 2 ? 0 : $0) }
        let picked = exprs[0].deps.picked(from: slots)
        XCTAssertEqual(picked, slots.indices.map { [2, 5, 70, 130].contains($0) ? slots[$0] : .null })
        XCTAssertEqual(exprs[3].deps.picked(from: slots), [])
        let program = RustExpressions(exprs, slots: slots.count)
        for index in exprs.indices {
            var whole = 0, some = 0
            let expected = program.evaluate(Int32(index), slots: slots, locals: [.int(3)], env: nil, work: &whole)
            XCTAssertNotEqual(expected, .null)
            XCTAssertEqual(program.evaluate(Int32(index), slots: exprs[index].deps.picked(from: slots), locals: [.int(3)], env: nil, work: &some), expected)
            XCTAssertEqual(some, whole)
        }
    }

    func testAnExpressionKnowsTheSlotsOfTheLongestChainOfCalls() {
        let nested = VM.callDepthLimit, last = nested + VM.tailDepthLimit
        var exprs = (0..<last).map { i in
            Expr(code: i < nested ? [.apply(Int32(i + 1), 0), .push(.int(1)), .binary(.add)] : [.apply(Int32(i + 1), 0)])
        }
        exprs.append(Expr(code: [.slot(1)]))
        Expr.link(&exprs)
        let slots: [Value] = [.int(5), .int(7)], program = RustExpressions(exprs, slots: 2)
        var work = 0
        XCTAssertEqual(program.evaluate(0, slots: slots, locals: [], env: nil, work: &work), .int(7 + nested))
        XCTAssertEqual(program.evaluate(0, slots: exprs[0].deps.picked(from: slots), locals: [], env: nil, work: &work), .int(7 + nested))
    }

    func testAValueTooLongToHandOverLeavesTheOtherExpressionsAlone() throws {
        let rt = try loomRuntime("""
        state title = "old"
        state note = ""
        VStack { Text(title + "!").id("title") }
        """, trust: .app)
        rt.set("note", .string(String(repeating: "a", count: 1 << 20 + 1)))
        rt.set("title", .string("new"))
        _ = rt.flush()
        XCTAssertEqual(element(rt, "title")?.style.text, "new!")
    }

    private func selectorRuntime() throws -> LoomRustSession {
        return try loomRuntime("""
        state selected = ""
        state rows = []
        List {
            for row in rows key row.id {
                Rect().hidden(selected == row.group)
            }
        }
        """, trust: .app)
    }

    private func selectorRow(_ id: Int, group: Value) -> Value {
        .record(["id": .int(id), "group": group])
    }

    func testRemovingLastRowReleasesSelectorKey() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        weak var released: LoomParsedSpans?
        do {
            let group = LoomParsedSpans(plain: "retired")
            released = group
            rt.set("rows", .list([selectorRow(1, group: .spans(group))]))
            _ = rt.flush()
            _ = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        }
        rt.unrealize(list, row: 0)
        rt.set("rows", .list([]))
        _ = rt.flush()
        withExtendedLifetime(rt) { XCTAssertNil(released) }
    }

    func testRebindingRowReleasesPreviousSelectorKey() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        weak var released: LoomParsedSpans?
        do {
            let group = LoomParsedSpans(plain: "previous")
            released = group
            rt.set("rows", .list([selectorRow(1, group: .spans(group))]))
            _ = rt.flush()
        }
        let rect = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        rt.set("rows", .list([selectorRow(1, group: .string("current"))]))
        _ = rt.flush()
        XCTAssertTrue(rt.realize(list, row: 0)?.children.first === rect)
        XCTAssertNil(released)
        XCTAssertFalse(rect.style.hidden)
        rt.set("selected", .string("current"))
        _ = rt.flush()
        XCTAssertTrue(rect.style.hidden)
    }

    func testNaNSelectorDoesNotRetainRetiredRowOrPreventRebinding() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        rt.set("rows", .list([selectorRow(1, group: .double(.nan))]))
        _ = rt.flush()
        weak var retired = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        rt.unrealize(list, row: 0)
        _ = rt.flush()
        XCTAssertNil(retired?.parent?.parent)
        let rect = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        XCTAssertFalse(rect.style.hidden)
        rt.set("rows", .list([selectorRow(1, group: .double(7))]))
        _ = rt.flush()
        rt.set("selected", .double(7))
        _ = rt.flush()
        XCTAssertTrue(rect.style.hidden)
    }

    func testTogglingRepeatedDetailsAddsAndDropsTheirDependencies() throws {
        let rt = try loomRuntime("""
        state expanded = false
        state unit = "kg"
        VStack {
            for i in range(80) {
                if expanded { Text(str(i) + unit) }
            }
        }
        """, encoded: true)
        _ = rt.flush()
        let list = try XCTUnwrap(rt.root.children.first)
        XCTAssertEqual(list.children.count, 80)
        XCTAssertTrue(texts(list).isEmpty)
        rt.set("expanded", .bool(true))
        _ = rt.flush()
        rt.set("unit", .string("g"))
        _ = rt.flush()
        let labels = list.children.compactMap { $0.children.first?.children.first?.style.text }
        XCTAssertEqual(labels, (0..<80).map { "\($0)g" })
        rt.set("expanded", .bool(false))
        _ = rt.flush()
        XCTAssertTrue(texts(list).isEmpty)
    }

    func testMembershipSelectorOnBindUpdatesOnlyChangedRowsAndKeepsParkedPool() throws {
        let doc = try LoomCompiler.compile("""
        component Tile(it, selected = false) {
            ZStack {
                Text(it.name)
                if selected { Rect().id("sel") }
            }
        }
        state picked = []
        state items = []
        ScrollView {
            LazyGrid(columns: 4, spacing: 2) {
                for it in items key it.id {
                    Tile(it: it, selected: contains(picked, it.id))
                }
            }
        }
        """)
        let items = (0..<60).map { Value.record(["id": .int($0), "name": .string("n\($0)")]) }
        let rt = LoomRustSession(document: doc, initialState: ["items": .list(items)], trust: .app)
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        for i in 0..<40 { _ = rt.realize(list, row: i) }
        _ = rt.flush()
        for i in 0..<10 { rt.unrealize(list, row: i) }
        _ = rt.flush()
        let before = rt.stats.evaluations
        rt.set("picked", .list([.int(15)]))
        _ = rt.flush()
        XCTAssertLessThan(rt.stats.evaluations - before, 15)
        XCTAssertNotNil(element(rt, "sel"))
        let reused = try XCTUnwrap(rt.realize(list, row: 45))
        _ = rt.flush()
        XCTAssertEqual(reused.key, .int(45))
        rt.set("picked", .list([.int(15), .int(45)]))
        _ = rt.flush()
        XCTAssertEqual(list.children.filter { row in
            func hasSel(_ e: Element) -> Bool { e.style.id == "sel" || e.children.contains(where: hasSel) }
            return hasSel(row)
        }.count, 2)
        rt.set("picked", .string("15"))
        _ = rt.flush()
        rt.set("picked", .list([]))
        _ = rt.flush()
        XCTAssertNil(element(rt, "sel"))
    }

    func testAParkedRowSeesASelectionThatChangedMeanwhileInsideItsInnerList() throws {
        let doc = try LoomCompiler.compile("""
        state picked = []
        state pressed = nil
        state items = []
        ScrollView {
            List {
                for it in items key it.id {
                    VStack {
                        for tag in it.tags {
                            let on = contains(picked, tag)
                            Text(on ? "on" : "off").opacity(pressed == tag ? 0.5 : 1)
                        }
                    }
                }
            }
        }
        """)
        let tags = Value.list([.string("a"), .string("b")])
        let items = (0..<4).map { Value.record(["id": .int($0), "tags": tags]) }
        let rt = LoomRustSession(document: doc, initialState: ["items": .list(items)], trust: .app)
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        func texts(_ e: Element) -> [String] { (e.kind == .text ? ["\(e.style.text) \(e.style.opacity)"] : []) + e.children.flatMap(texts) }
        XCTAssertEqual(texts(try XCTUnwrap(rt.realize(list, row: 0))), ["off 1.0", "off 1.0"])
        _ = rt.flush()
        rt.unrealize(list, row: 0)
        _ = rt.flush()
        rt.set("picked", .list([.string("b")]))
        rt.set("pressed", .string("a"))
        _ = rt.flush()
        let reused = try XCTUnwrap(rt.realize(list, row: 1))
        _ = rt.flush()
        XCTAssertEqual(texts(reused), ["off 0.5", "on 1.0"])
        rt.set("picked", .list([.string("a")]))
        _ = rt.flush()
        XCTAssertEqual(texts(reused), ["on 0.5", "off 1.0"])
    }
}
