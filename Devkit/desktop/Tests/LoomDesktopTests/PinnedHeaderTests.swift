@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class PinnedHeaderTests: XCTestCase {
    private let size = CGSize(width: 200, height: 200)
    private var events: [String] = []

    private static func page(_ loops: String..., tail: String = "") -> String {
        "state rows = []\nScrollView { List(spacing: 0) { \(loops.map { "for row in rows key row.id { \($0) }" }.joined(separator: "\n"))\n\(tail) } }.fillWidth().fillHeight()"
    }

    private static func headed(_ header: String, row: String = ".onTap { emit(\"row\", row.id) }") -> String {
        "if row.head { \(header) } else { Rect().fillWidth().frame(height: 40)\(row) }"
    }

    private static func list(_ modifiers: String = ".sticky()", header: String = ".onTap { emit(\"header\", row.id) }", tail: String = "", row: String = "") -> String {
        page("""
        if row.head { ZStack { Image("head-\\(row.id)").fillWidth().fillHeight() }.fillWidth().frame(height: 30)\(header)\(modifiers).id("head-\\(row.id)") }
        else { ZStack { Image("row-\\(row.id)").fillWidth().fillHeight() }.fillWidth().frame(height: 40).onTap { emit("row", row.id) }\(row).id("row-\\(row.id)") }
        """, tail: tail)
    }

    private static func rows(_ sections: Int = 6, _ count: Int = 5) -> [String: Value] {
        ["rows": .list((0..<sections).flatMap { section in (0...count).map { .record(["id": .int(section * 100 + $0), "head": .bool($0 == 0)]) } })]
    }

    private func open(_ source: String, _ state: [String: Value] = PinnedHeaderTests.rows()) throws -> Screen {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: state)
        screen.hear { name, values in self.events.append(([name] + values.map(\.text)).joined(separator: " ")) }
        events = []
        show(screen)
        return screen
    }

    private func show(_ screen: Screen, at offset: CGFloat = 0, time: Double = 0) {
        jump(screen, to: offset)
        screen.frame(size, scale: 1, time: time)
    }

    private func jump(_ screen: Screen, to offset: CGFloat) {
        let root: Element = screen.runtime.root
        screen.scrollActions.glide(root, by: offset - root.scrollOffset.y, animated: false, in: screen)
    }

    private func click(_ screen: Screen, _ y: Double, x: Double = 50, button: UInt32 = 0) {
        screen.click(CGPoint(x: x, y: y), button: button)
    }

    func testClicksReachTheHeaderAndNotTheRowsUnderIt() throws {
        let screen = try open(Self.list())
        show(screen, at: 100)
        click(screen, 10)
        click(screen, 35)
        XCTAssertEqual(events, ["header 0", "row 3"])
        events = []
        show(screen, at: 215)
        click(screen, 10)
        click(screen, 20)
        XCTAssertEqual(events, ["header 0", "header 100"])
        let plain = try open(Self.list(header: ""))
        show(plain, at: 100)
        click(plain, 10)
        XCTAssertEqual(events, [])
        click(plain, 35)
        XCTAssertEqual(events, ["row 3"])
    }

    func testHoverReachesTheHeaderAndNotTheRowsUnderIt() throws {
        let screen = try open(Self.list(header: ".onHover { emit(\"header\", row.id, hovering) }", row: ".onHover { emit(\"over\", row.id, hovering) }"))
        show(screen, at: 100)
        events = []
        screen.move(CGPoint(x: 50, y: 10), held: false)
        XCTAssertEqual(events, ["header 0 true"])
        screen.move(CGPoint(x: 50, y: 35), held: false)
        XCTAssertEqual(Set(events.dropFirst()), ["header 0 false", "over 3 true"])
    }

    func testAClickBesideTheLabelOfAClearHeaderReachesTheRow() throws {
        let screen = try open(Self.page(Self.headed("HStack(spacing: 0) { Rect().fill(.red).frame(width: 60, height: 30); Spacer() }.fillWidth().sticky()")))
        show(screen, at: 100)
        click(screen, 5)
        XCTAssertEqual(events, [])
        click(screen, 5, x: 150)
        XCTAssertEqual(events, ["row 2"])
    }

    func testAClickBesideTheTextOfAWideHeaderReachesTheRow() throws {
        prepareDesktopText()
        let screen = try open(Self.page(Self.headed("Text(\"Head\").fillWidth().frame(height: 30).sticky()")))
        show(screen, at: 100)
        click(screen, 15, x: 5)
        XCTAssertEqual(events, [])
        click(screen, 15, x: 150)
        XCTAssertEqual(events, ["row 3"])
    }

    func testAnInvisibleHeaderLetsClicksThrough() throws {
        let screen = try open(Self.list(header: ".opacity(0)"))
        show(screen, at: 100)
        click(screen, 5)
        XCTAssertEqual(events, ["row 2"])
    }

    func testConsecutiveLoopsKeepTheTopmostHeaderInteractive() throws {
        let loops = [("one", "first", ".sticky(\"fixed\")"), ("two", "second", ".sticky()")].map { image, name, sticky in
            Self.headed("Image(\"\(image)\").fillWidth().frame(height: 40).background(.card)\(sticky).onTap { emit(\"\(name)\") }.id(\"\(name)\")", row: "")
        }
        let screen = try open(Self.page(loops[0], loops[1]), Self.rows(1, 8))
        for offset in [359, 360, 361, 390, 360, 359] {
            show(screen, at: CGFloat(offset))
            events = []
            click(screen, 10)
            XCTAssertEqual(events, [offset <= 360 ? "first" : "second"])
        }
    }

    func testTooltipFollowsThePinnedHeaderAndThenTheRow() throws {
        let screen = try open(Self.list(header: ".tooltip(\"Title\")", row: ".tooltip(\"Body\")"))
        show(screen, at: 100)
        screen.move(CGPoint(x: 50, y: 10), held: false)
        show(screen, at: 100, time: 1.1)
        XCTAssertEqual(screen.tooltip?.text, "Title")
        XCTAssertEqual(screen.tooltip?.at, CGPoint(x: 50, y: 10))
        screen.move(CGPoint(x: 50, y: 35), held: false)
        XCTAssertEqual(screen.tooltip?.text, "Body")
    }

    func testOnlyTheVisibleEdgeOfAnEmptyHeaderBlocksRows() throws {
        for (decoration, blocksEdge) in [(".border(.red, width: 2)", true), (".border(.red, top: 2)", true), (".border(.clear, width: 2)", false), (".hoverColor(.clear)", false), (".border(.red, width: 2).hoverColor(.clear)", true)] {
            let screen = try open(Self.page(Self.headed("ZStack {}.fillWidth().frame(height: 30).background(.clear)\(decoration).sticky()")))
            show(screen, at: 90)
            click(screen, 1)
            XCTAssertEqual(events, blocksEdge ? [] : ["row 2"], decoration)
            events = []
            click(screen, 10)
            XCTAssertEqual(events, ["row 2"], decoration)
        }
    }

    func testAnEmptyHeaderBlocksRowsWhileItsHoverColorShows() throws {
        for (decoration, blocks) in [(".hoverColor(.red)", true), (".border(.accent, width: 2).hoverColor(.red)", true), (".hoverColor(.clear)", false)] {
            let screen = try open(Self.page(Self.headed("ZStack {}.fillWidth().frame(height: 30)\(decoration).sticky()")))
            show(screen, at: 90)
            screen.move(CGPoint(x: 50, y: 10), held: false)
            click(screen, 10)
            XCTAssertEqual(events, blocks ? [] : ["row 2"], decoration)
        }
    }

    private static func mixed(_ modifiers: String = "", row: String = "") -> String {
        page("""
        if row.head { ZStack { Image("head-\\(row.id)").fillWidth().fillHeight() }.fillWidth().frame(height: 30)\(modifiers).sticky().id("head-\\(row.id)") }
        ZStack { Image("row-\\(row.id)").fillWidth().fillHeight() }.fillWidth().frame(height: 40)\(row).id("row-\\(row.id)")
        """)
    }

    func testClicksAndHoverFollowAHeaderAndLeaveItsRowInPlace() throws {
        let tap = ".onTap { emit(\"header\", row.id) }.onHover { emit(\"over header\", hovering) }"
        let screen = try open(Self.mixed(tap, row: ".onTap { emit(\"row\", row.id) }.onHover { emit(\"over\", row.id, hovering) }"))
        show(screen, at: 35)
        events = []
        for y in [10.0, 32, 37] { click(screen, y) }
        XCTAssertEqual(events.filter { !$0.hasPrefix("over") }, ["header 0", "row 0", "row 1"])
        show(screen, at: 100)
        events = []
        for y in [10.0, 35] { click(screen, y) }
        XCTAssertEqual(events.filter { !$0.hasPrefix("over") }, ["header 0", "row 2"])
        show(screen, at: 35)
        screen.move(CGPoint(x: 50, y: 150), held: false)
        events = []
        screen.move(CGPoint(x: 50, y: 10), held: false)
        XCTAssertTrue(events.contains("over header true"))
        XCTAssertFalse(events.contains("over 0 true"))
        events = []
        screen.move(CGPoint(x: 50, y: 32), held: false)
        XCTAssertEqual(Set(events), ["over header false", "over 0 true"])
    }

    func testOnlyTheHeaderOfARowReportsAPinnedFrame() throws {
        func label(_ name: String) -> String { ".onTap { emit(\"tap\") }.accessibilityLabel(\"\(name) \\(row.id)\")" }
        let screen = try open(Self.mixed(label("Head"), row: label("Row")))
        show(screen, at: 10)
        let frames = Dictionary(uniqueKeysWithValues: screen.accessNodes().map { ($0.label, $0.frame) }.filter { ["Head 0", "Row 0"].contains($0.0) })
        XCTAssertEqual(frames, ["Head 0": CGRect(x: 0, y: 0, width: 200, height: 30), "Row 0": CGRect(x: 0, y: 20, width: 200, height: 40)])
    }

    func testAFixedHeaderStaysOverWhatFollowsInItsList() throws {
        let tail = "ZStack { Image(\"tail\").fillWidth().fillHeight() }.fillWidth().frame(height: 900).onTap { emit(\"tail\") }"
        let screen = try open(Self.list(".sticky(\"fixed\")", tail: tail), Self.rows(1))
        show(screen, at: 400)
        click(screen, 10)
        click(screen, 35)
        XCTAssertEqual(events, ["header 0", "tail"])
    }

    func testAHeaderStaysOverRaisedRows() throws {
        let screen = try open(Self.list(row: ".zIndex(row.id % 3)"))
        show(screen, at: 240)
        click(screen, 10)
        click(screen, 35)
        XCTAssertEqual(events, ["header 100", "row 101"])
    }

    func testAHeaderStaysOverRowsThatBendAtTheBottom() throws {
        let screen = try open(Self.list() + ".bendsBottom()")
        show(screen, at: 240)
        click(screen, 10)
        XCTAssertEqual(events, ["header 100"])
    }

    func testAPinnedHeaderTiltsTowardThePointer() throws {
        let source = Self.page(Self.headed("""
        ZStack { Rect().fill("#ff0000").fillWidth().fillHeight() }.fillWidth().frame(height: 30)
            .pointerTransform(parallaxX: 40, raw: true).sticky()
        """, row: ".fill(\"#0000ff\")"))
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: Self.rows())
        screen.clock.uptime = { 0 }
        screen.frame(size, scale: 1, time: 0)
        XCTAssertTrue(screen.scroll(CGPoint(x: 100, y: 100), dx: 0, dy: -100, precise: true))
        screen.frame(size, scale: 1, time: 0.1)
        screen.move(CGPoint(x: 150, y: 15), held: false)
        for frame in 1...300 { screen.frame(size, scale: 1, time: 0.1 + Double(frame) / 60) }
        let picture = try paintedData(size) { _ in screen.frame(self.size, scale: 1, time: 5.2) }
        let pixels = try capturedPixels(picture, byteCount: 160_000) { read in _ = try paintedData(self.size) { _ in read() } }
        let edge = (15 * 200 + 20) * 4
        XCTAssertEqual(Array(pixels[(edge - 4)..<(edge + 4)]), [255, 0, 0, 255, 0, 0, 255, 255])
    }

    func testAClickBeforeTheNextFrameUsesTheNewOffset() throws {
        let screen = try open(Self.list())
        show(screen, at: 100)
        jump(screen, to: 120)
        click(screen, 10)
        XCTAssertEqual(events, ["header 0"])
    }

    func testAPressInTheHeaderGetsLocalPoints() throws {
        let screen = try open(Self.list(header: ".onTap { emit(\"at\", x, y) }.onMenu { emit(\"menu\", row.id) }"))
        show(screen, at: 100)
        click(screen, 12)
        click(screen, 12, button: 1)
        XCTAssertEqual(events, ["at 50 12", "menu 0"])
    }

    func testAccessibilityReportsThePinnedFrame() throws {
        let screen = try open(Self.list(header: ".onTap { emit(\"header\", row.id) }.accessibilityLabel(\"Section \\(row.id)\")"))
        show(screen, at: 100)
        let node = try XCTUnwrap(screen.accessNodes().first { $0.label == "Section 0" })
        XCTAssertEqual(node.frame, CGRect(x: 0, y: 0, width: 200, height: 30))
        screen.perform(node, .press, value: 0, text: "")
        XCTAssertEqual(events, ["header 0"])
    }

    func testAJumpUpdatesThePinnedButtonAndItsAction() throws {
        let header = ".onTap { emit(\"header\", row.id) }.accessibilityLabel(\"Section \\(row.id)\")"
        let screen = try open(Self.list(header: header).replacingOccurrences(of: "height: 30", with: "height: 40"), Self.rows(40, 20))
        screen.move(CGPoint(x: 50, y: 10), held: false, modifiers: 0)
        for (step, section) in [0, 22, 1, 31, 0].enumerated() {
            let offset = CGFloat(section * 840 + 300)
            show(screen, at: offset, time: Double(step + 1))
            let id = section * 100
            let buttons = screen.accessNodes().filter { $0.label.hasPrefix("Section ") && $0.frame.minY == 0 }
            XCTAssertEqual(buttons.count, 1)
            let button = try XCTUnwrap(buttons.first)
            XCTAssertEqual(button.role, .button)
            XCTAssertEqual(button.label, "Section \(id)")
            XCTAssertEqual(button.frame, CGRect(x: 0, y: 0, width: 200, height: 40))
            XCTAssertTrue(button.allowed.contains(.press))
            screen.perform(button, .press, value: 0, text: "")
            click(screen, 10)
            XCTAssertEqual(events, ["header \(id)", "header \(id)"])
            events = []
        }
    }

    func testADragOnThePinnedHeaderDoesNotMoveTheRowUnderIt() throws {
        let screen = try open("""
        state rows = []
        ScrollView {
            List(spacing: 0) {
                for row in rows key row.id { Rect().fillWidth().frame(height: row.head ? 30 : 40).sticky(row.head).id(row.id) }.onMove { emit("move", from, to) }
            }
        }.fillWidth().fillHeight()
        """)
        show(screen, at: 100)
        screen.down(CGPoint(x: 50, y: 10), button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: 50, y: 90), held: true)
        XCTAssertFalse(screen.rustHoldsRow)
        screen.up(CGPoint(x: 50, y: 90), button: 0, clicks: 1, modifiers: 0)
        screen.down(CGPoint(x: 50, y: 50), button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: 50, y: 90), held: true)
        XCTAssertTrue(screen.rustHoldsRow)
    }

}
