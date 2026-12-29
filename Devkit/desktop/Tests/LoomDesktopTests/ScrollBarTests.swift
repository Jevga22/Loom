@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ScrollBarTests: ScreenTestCase {
    private static let rows = """
    VStack(spacing: 0) {
        for row in range(25) key row {
            Rect().frame(width: 200, height: 40).onTap { emit("tap", row) }.onHover { emit("hover", row, hovering) }.onPress { emit("press", row) }.onDrag { emit("drag", row) }
        }.onMove { emit("move", from, to) }
    }
    """

    private func list(_ modifiers: String = "") -> String { "ScrollView { \(Self.rows) }.fillWidth().fillHeight()\(modifiers)" }

    private func scroll(_ screen: Screen) throws -> Element {
        try XCTUnwrap(screen.hit(CGPoint(x: 100, y: 100)) { $0.kind == .scroll }?.element)
    }

    private func press(_ screen: Screen, _ x: Double, _ y: Double, modifiers: UInt32 = 0) { screen.down(CGPoint(x: x, y: y), button: 0, clicks: 1, modifiers: modifiers) }
    private func drag(_ screen: Screen, _ x: Double, _ y: Double) { screen.move(CGPoint(x: x, y: y), held: true) }
    private func hover(_ screen: Screen, _ x: Double, _ y: Double) { screen.move(CGPoint(x: x, y: y), held: false) }
    private func release(_ screen: Screen, _ x: Double, _ y: Double) { screen.up(CGPoint(x: x, y: y), button: 0, clicks: 1, modifiers: 0) }

    private func step(_ screen: Screen, _ seconds: Double = 1) {
        time += seconds
        screen.frame(size, scale: 1, time: time)
    }

    func testAClickOnTheTrackPagesTowardsThePointer() throws {
        let screen = try open(list()), scroll = try scroll(screen)
        for offset in [176, 352] {
            press(screen, 195, 190)
            drag(screen, 195, 100)
            release(screen, 195, 190)
            step(screen)
            XCTAssertEqual(scroll.scrollOffset.y, CGFloat(offset))
        }
        for offset in [176, 0, 0] {
            press(screen, 195, 1)
            release(screen, 195, 1)
            step(screen)
            XCTAssertEqual(scroll.scrollOffset.y, CGFloat(offset))
        }
        press(screen, 195, 100, modifiers: 4)
        XCTAssertEqual(scroll.scrollOffset.y, 400, accuracy: 0.01)
        XCTAssertEqual(events, [])
    }

    func testALostButtonOrAMissingViewEndsTheDrag() throws {
        let screen = try open("state shown = true\nif shown { \(list()) } else { Rect().fillWidth().fillHeight().onTap { emit(\"below\") } }")
        let scroll = try scroll(screen)
        press(screen, 195, 10)
        drag(screen, 195, 90)
        hover(screen, 100, 90)
        XCTAssertFalse(screen.bar.isPressed)
        drag(screen, 195, 160)
        XCTAssertEqual(scroll.scrollOffset.y, 400, accuracy: 0.01)
        release(screen, 195, 160)
        press(screen, 195, 90)
        XCTAssertNotNil(screen.bar.held)
        screen.show(["shown": .bool(false)])
        step(screen)
        XCTAssertNil(screen.bar.held)
        drag(screen, 195, 20)
        release(screen, 195, 20)
        XCTAssertEqual(scroll.scrollOffset.y, 400, accuracy: 0.01)
        XCTAssertFalse(events.contains("below"))
        press(screen, 195, 20)
        release(screen, 195, 20)
        XCTAssertEqual(events.last, "below")
    }

    func testTheSkinShapesTheTrackAndKeepsDraggingOnIt() throws {
        hold(LoomScrollIndicator.style, .init(width: 8, radius: 2, inset: 4, day: nil, night: nil, top: 6, bottom: 7, hoverWidth: 10)) { LoomScrollIndicator.style = $0 }
        let screen = try open(list(".scrollerInsets(top: 10, bottom: 40).contentInsets(top: 30, bottom: 20)")), scroll = try scroll(screen)
        let track = try XCTUnwrap(ScrollBar.Track(scroll))
        XCTAssertEqual(track.top, 36)
        XCTAssertEqual(track.length, 117)
        XCTAssertEqual(track.knob.minY, 36)
        XCTAssertEqual(track.knob.minX, 188)
        XCTAssertEqual(track.knob.width, 8)
        XCTAssertEqual(track.rect(expanded: true).minX, 186)
        XCTAssertEqual(track.rect(expanded: true).width, 10)
        press(screen, 187, track.knob.midY)
        XCTAssertTrue(screen.bar.shown === scroll)
        drag(screen, 187, track.top + track.length / 2)
        XCTAssertEqual(scroll.scrollOffset.y, scroll.maxScrollOffset / 2, accuracy: 0.01)
        drag(screen, 187, track.top + track.length + 20)
        XCTAssertEqual(scroll.scrollOffset.y, scroll.maxScrollOffset, accuracy: 0.01)
        XCTAssertEqual(try XCTUnwrap(ScrollBar.Track(scroll)).knob.maxY, 153)
        release(screen, 187, 190)
        LoomScrollIndicator.style = nil
        let plain = try XCTUnwrap(ScrollBar.Track(scroll))
        XCTAssertEqual(plain.top, 10)
        XCTAssertEqual(plain.knob.minX, 195)
        XCTAssertEqual(plain.knob.width, 3)
        XCTAssertEqual(plain.knob.maxY, 160, accuracy: 0.000001)
        LoomScrollIndicator.style = .init(width: 14, radius: 2, inset: 4, day: nil, night: nil, hoverWidth: 5)
        let narrowHover = try XCTUnwrap(ScrollBar.Track(scroll))
        XCTAssertTrue(narrowHover.contains(CGPoint(x: 183, y: narrowHover.knob.midY)))
    }

    func testTheSkinSetsTheIndicatorClock() throws {
        hold(LoomScrollIndicator.style, .init(width: 8, radius: 2, inset: 4, day: nil, night: nil, hold: 0.4, fade: 0.6)) { LoomScrollIndicator.style = $0 }
        let screen = try open(list()), scroll = try scroll(screen)
        var now = 0.0
        screen.clock.uptime = { now }
        func frame(_ at: Double) {
            now = at
            screen.frame(size, scale: 1, time: now)
        }
        frame(10)
        screen.scroll(CGPoint(x: 100, y: 100), dx: 0, dy: -20, precise: false)
        frame(10)
        XCTAssertEqual(screen.indicator(scroll), 1)
        frame(10.3)
        XCTAssertEqual(screen.indicator(scroll), 1)
        frame(10.7)
        XCTAssertEqual(screen.indicator(scroll), 0.5, accuracy: 0.001)
        frame(11.1)
        XCTAssertEqual(screen.indicator(scroll), 0)
        hover(screen, 195, 100)
        frame(15)
        XCTAssertEqual(screen.indicator(scroll), 1)
    }

    private func indicatorPicture(_ theme: String, style: LoomScrollIndicator.Style?, expanded: Bool = false, age: Double = 0) throws -> TestPNG.Picture {
        let saved = LoomScrollIndicator.style
        defer { LoomScrollIndicator.style = saved }
        LoomScrollIndicator.style = style
        let stage = try PaintStage(list(), size, theme: theme)
        let root = stage.session.layout(in: size)
        var found: Element? = root.kind == .scroll ? root : nil
        root.forEachDescendant { if $0.kind == .scroll { found = $0 } }
        let scroll = try XCTUnwrap(found)
        if expanded { _ = stage.painter.bar.show(scroll) } else { stage.painter.scrolled = (scroll, 0) }
        return try XCTUnwrap(TestPNG.decode(try stage.shot(age)))
    }

    func testTheSkinPaintsDayAndNightColorsAndTheCornerRadius() throws {
        let day = LoomColor.loomSRGB(red: 1, green: 0, blue: 0, alpha: 1)
        let night = LoomColor.loomSRGB(red: 0, green: 0, blue: 1, alpha: 1)
        func style(_ radius: CGFloat) -> LoomScrollIndicator.Style {
            .init(width: 8, radius: radius, inset: 4, day: day, night: night, top: 6, hoverWidth: 10)
        }
        let square = try indicatorPicture("Day", style: style(0))
        let round = try indicatorPicture("Day", style: style(4))
        let dark = try indicatorPicture("Night", style: style(2))
        XCTAssertTrue(square.rgb(192, 16) == (255, 0, 0))
        XCTAssertTrue(round.rgb(192, 16) == (255, 0, 0))
        XCTAssertTrue(dark.rgb(192, 16) == (0, 0, 255))
        XCTAssertTrue(square.rgb(188, 6) == (255, 0, 0))
        XCTAssertFalse(round.rgb(188, 6) == (255, 0, 0))
        let wide = try indicatorPicture("Day", style: style(2), expanded: true)
        XCTAssertTrue(wide.rgb(186, 16) == (255, 0, 0))
        XCTAssertFalse(round.rgb(186, 16) == (255, 0, 0))
    }

    func testTheSkinUsesThePaletteForMissingColorsAndCombinesAlphaWithFade() throws {
        var style = LoomScrollIndicator.Style(width: 8, radius: 2, inset: 4, day: nil, night: nil, hold: 1, fade: 1)
        for theme in ["Day", "Night"] {
            let palette = try Palette(file: nil, name: theme)
            let text = palette.ink(.token("text"), "text").faded(0.35)
            let previousInk = LoomColor.loomSRGB(red: text.r, green: text.g, blue: text.b, alpha: text.a)
            let previous = LoomScrollIndicator.Style(width: LoomScroller.width, radius: LoomScroller.width / 2, inset: LoomScroller.inset, day: previousInk, night: previousInk)
            XCTAssertEqual(try indicatorPicture(theme, style: nil).rgba, try indicatorPicture(theme, style: previous).rgba)
            style.day = nil
            style.night = nil
            let fallback = try indicatorPicture(theme, style: style)
            let ink = palette.ink(.token("secondary"), "secondary").opaque(0.6)
            let color = LoomColor.loomSRGB(red: ink.r, green: ink.g, blue: ink.b, alpha: ink.a)
            if theme == "Day" { style.day = color } else { style.night = color }
            XCTAssertEqual(try indicatorPicture(theme, style: style).rgba, fallback.rgba)
        }
        style.day = .loomSRGB(red: 1, green: 0, blue: 0, alpha: 1)
        let full = try indicatorPicture("Day", style: style)
        let fading = try indicatorPicture("Day", style: style, age: 1.5)
        style.day = .loomSRGB(red: 1, green: 0, blue: 0, alpha: 0.5)
        let translucent = try indicatorPicture("Day", style: style)
        XCTAssertEqual(fading.rgba, translucent.rgba)
        XCTAssertFalse(full.rgb(192, 16) == translucent.rgb(192, 16))
    }

    func testAPressElsewhereKeepsThePointerOverTheBar() throws {
        prepareDesktopText()
        let screen = try open("ScrollView { Text(\"\(String(repeating: "word ", count: 400))\").selectable() }.fillWidth().fillHeight()")
        let scroll = try scroll(screen)
        press(screen, 20, 10)
        drag(screen, 195, 60)
        XCTAssertNil(screen.bar.shown)
        XCTAssertNotNil(screen.selectedText)
        release(screen, 195, 60)
        let selected = screen.selectedText
        press(screen, 195, 12)
        drag(screen, 100, 60)
        release(screen, 100, 60)
        XCTAssertGreaterThan(scroll.scrollOffset.y, 0)
        XCTAssertEqual(screen.selectedText, selected)
    }

    func testTheBarOfAnEmbeddedScreenAndTheOneAroundIt() throws {
        let window = try open("HStack(spacing: 0) { Media(\"screen:child\").frame(width: 100, height: 200); ScrollView { Media(\"screen:other\").frame(width: 100, height: 1000) }.frame(width: 100, height: 200) }")
        let child = try open("ScrollView { Rect().frame(width: 100, height: 1000).onTap { emit(\"tap\") } }.fillWidth().fillHeight()")
        let other = try open("Rect().fillWidth().fillHeight().onTap { emit(\"other\") }")
        window.embedded = { $0 == "screen:child" ? child : $0 == "screen:other" ? other : nil }
        step(window)
        press(window, 95, 10)
        drag(window, 150, 90)
        XCTAssertNotNil(child.bar.held)
        hover(window, 150, 90)
        XCTAssertNil(child.bar.held)
        press(window, 195, 10)
        drag(window, 50, 90)
        release(window, 50, 90)
        let outer = try XCTUnwrap(window.hit(CGPoint(x: 150, y: 100)) { $0.kind == .scroll }?.element)
        XCTAssertEqual(outer.scrollOffset.y, 400, accuracy: 0.01)
        XCTAssertEqual(events, [])
    }

    func testTheBarOfAnEmbeddedScreenKeepsTheFocusAroundIt() throws {
        let window = try open("""
        state note = ""
        VStack(spacing: 0) {
            TextField("Note", text: $note).frame(width: 200, height: 40).onFocus { emit("focus", focused) }
            Media("screen:child").frame(width: 200, height: 160)
        }
        """)
        let child = try open(list())
        window.embedded = { $0 == "screen:child" ? child : nil }
        step(window)
        press(window, 100, 20)
        release(window, 100, 20)
        press(window, 195, 60)
        drag(window, 195, 120)
        XCTAssertNotNil(child.bar.held)
        release(window, 195, 120)
        XCTAssertEqual(events, ["focus true"])
    }

    func testFilesDroppedOnTheBarReachTheScreenBelow() throws {
        let window = try open("ScrollView { Media(\"screen:child\").frame(width: 200, height: 1000) }.fillWidth().fillHeight()")
        let child = try open("Rect().fillWidth().fillHeight().onDrop { emit(\"drop\", files.count) }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        step(window)
        window.files = ["/tmp/a.png"]
        XCTAssertTrue(window.dropFiles(at: CGPoint(x: 195, y: 100)))
        XCTAssertEqual(events, ["drop 1"])
    }
}
