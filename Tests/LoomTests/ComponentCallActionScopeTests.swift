import LoomGeometry
import LoomCompiler
import LoomCore
import XCTest

final class ComponentCallActionScopeTests: XCTestCase {
    private func run(_ source: String, id: String, kind: (Element) -> Int32?, arguments: [Value]) throws -> [(String, [Value])] {
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        let page = LoomTestPage(document: doc)
        var events: [(String, [Value])] = []
        page.onEmit = { events.append(($0, $1)) }
        let element = try XCTUnwrap(page.element(id))
        page.perform(action: try XCTUnwrap(kind(element)), on: element, arguments: arguments)
        return events
    }

    private let component = """
    state rows = [["key": "a"], ["key": "b"]]
    component Part(key) {
        let idp = key + "-p"
        let s = 3
        ZStack { Rect().frame(width: s, height: s).id(idp) }.id("part-" + key)
    }
    """

    func testOnDragOnComponentCallReadsCallerLocalsAndHandlerValues() throws {
        let source = component + """

        VStack {
            for row in rows key row.key {
                let st = row.key + "!"
                Part(key: row.key).onDrag { emit("drag", row.key, st, dx, dy, ended) }
            }
        }
        """
        let events = try run(source, id: "part-b", kind: { $0.style.onDrag }, arguments: [.double(12), .double(-7), .bool(true), .double(1), .double(2)])
        XCTAssertEqual(events.count, 1)
        XCTAssertEqual(events.first?.1, [.string("b"), .string("b!"), .double(12), .double(-7), .bool(true)])
    }

    func testOnHoverOnComponentCallReadsItsValue() throws {
        let source = component + """

        VStack {
            for row in rows key row.key {
                Part(key: row.key).onHover { emit("hover", row.key, hovering) }
            }
        }
        """
        let events = try run(source, id: "part-a", kind: { $0.style.onHover }, arguments: [.bool(true)])
        XCTAssertEqual(events.first?.1, [.string("a"), .bool(true)])
    }

    func testLocalsOfAnOnTapKeepTheirValuesWhenTheControlPassesOne() throws {
        let source = """
        state draft = "  hello  "
        state tab = 0
        VStack {
            for row in ["a"] {
                TextField("Message", text: $draft).onTap {
                    let text = trim(draft)
                    if text != "" { let line = row + ": " + text; emit("send", text, line) }
                }.id("field")
                Segments(titles: ["One", "Two"], binding: $tab).onTap { let name = "tab"; emit("pick", name) }.id("tabs")
                Slider(value: $tab).onChange { let doubled = newValue * 2; emit("change", newValue, doubled) }.id("slider")
            }
        }
        """
        let submitted = try run(source, id: "field", kind: { $0.style.onTap }, arguments: [.string("  hello  ")])
        XCTAssertEqual(submitted.first?.1, [.string("hello"), .string("a: hello")])
        let picked = try run(source, id: "tabs", kind: { $0.style.onTap }, arguments: [.int(1)])
        XCTAssertEqual(picked.first?.1, [.string("tab")])
        let changed = try run(source, id: "slider", kind: { $0.style.onChange }, arguments: [.int(3)])
        XCTAssertEqual(changed.first?.1, [.int(3), .int(6)])
        let point = "VStack { Text(\"x\").onTap { let across = x * 2; emit(\"tap\", across, y) }.id(\"text\") }"
        let tapped = try run(point, id: "text", kind: { $0.style.onTap }, arguments: [.int(4), .int(5), .int(6), .int(7), .list([])])
        XCTAssertEqual(tapped.first?.1, [.int(8), .int(5)])
    }

    func testRenamingStateKeepsScrollArgumentsInOrderAfterOuterLocals() throws {
        let source = """
        state phase = "screen"
        VStack {
            for row in ["one"] {
                Rect().id("target")
                    .onScroll { emit("scroll", row, [dx, dy, phase, momentum, x, y, t, precise, modifiers, inverted, momentumPhase]) }
                    .onTap { emit("tap", row, phase) }
            }
        }
        """
        let renamed = try LoomElementSource.edit(source, ["op": "rename", "from": "phase", "toName": "screenPhase"])
        let values: [Value] = [.int(3), .int(4), .string("changed"), .bool(false), .int(10), .int(20), .int(50),
                               .bool(true), .list([.string("shift")]), .bool(false), .string("none")]
        for text in [source, renamed] {
            let scroll = try run(text, id: "target", kind: { $0.style.onScroll }, arguments: values)
            XCTAssertEqual(scroll.first?.1, [.string("one"), .list(values)])
            let tap = try run(text, id: "target", kind: { $0.style.onTap }, arguments: [])
            XCTAssertEqual(tap.first?.1, [.string("one"), .string("screen")])
        }
    }

    func testJointOnComponentCallKeepsTheComponentsOwnJointArguments() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        component Box(anchor) { Rect().frame(width: 4, height: 4).body(.dynamic).joint(anchor, kind: .rope) }
        VStack { Box("a").joint("b").id("box") }
        """))
        let joints = try XCTUnwrap(runtime.element("box")?.style.joint.asList)
        let targets = joints.compactMap { joint -> String? in
            guard case let .record(fields) = joint else { return nil }
            return fields["to"]?.asString
        }
        XCTAssertEqual(targets, ["a", "b"])
    }

    func testModuleActionThroughTheHostWithAShadowedType() throws {
        let picker = """
        export type Pick { label: string }
        component Picker(selected) {
            Button("pick") {
                let next: Pick = ["label": "A"]
                let all: [Pick] = [next]
                selected = all[0].label
            }.id("pick")
        }
        """
        let document = try LoomCompiler.compile("""
        import ui from "./ui.loom"
        type Pick { count: int }
        state chosen = ""
        VStack { ui.Picker(selected: $chosen) }
        """, modules: { path, _ in
            XCTAssertEqual(path, "./ui.loom")
            return LoomModuleSource(id: path, text: picker)
        })
        let runtime = LoomTestPage(document: document)
        let element = try XCTUnwrap(runtime.element("pick"))
        runtime.perform(action: try XCTUnwrap(element.style.onTap), on: element)
        XCTAssertEqual(runtime.value(of: "chosen"), .string("A"))
    }

    func testDuplicateComponentErrorKeepsItsLocationInSwift() throws {
        let components = #"""
        component Header { Text("First") }
        export component Header { Text("Second") }
        """#
        let source = components + "\nHeader()"
        XCTAssertThrowsError(try LoomCompiler.compile(source)) { error in
            let failure = error as? CompileError
            XCTAssertEqual(failure?.message, "duplicate component Header")
            XCTAssertEqual(failure?.line, 2)
            XCTAssertEqual(failure?.column, 18)
        }
    }
}
