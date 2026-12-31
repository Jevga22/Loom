@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
@_spi(LoomDesktop) import LoomUI
import XCTest

final class HostedTextMorphTests: DesktopStageTextTestCase {
    private let size = CGSize(width: 320, height: 520), registry = LoomHostText(limit: 16, keepsTextForRegistration: true)
    private let red = LoomColor(red: 1, green: 0, blue: 0, alpha: 1)
    private var view: LoomView?, revision = 0

    override func tearDown() {
        view = nil
        LoomView.makeSurface = nil
        super.tearDown()
    }

    private func label(_ text: String, size: CGFloat = 20) -> LoomCoreTextBackend.Label { LoomCoreTextBackend.Label(text, font: .systemFont(ofSize: size), color: .black) }

    private func layout(_ text: String, size: CGFloat = 20, width: CGFloat = 1000, lineLimit: Int? = nil) throws -> LoomHostTextLayout {
        try XCTUnwrap(label(text, size: size).layout(width: width, lineLimit: lineLimit)).withFixedColors()
    }

    private func spans(_ layout: LoomHostTextLayout) -> Value {
        revision += 1
        let id = "chat/message.v\(revision)"
        return LoomHostText.spans(id: id, generation: registry.register(id, layout), text: layout.string as String)
    }

    private func open(_ layout: LoomHostTextLayout, _ modifiers: String = "", viewport: CGSize? = nil) throws -> Screen {
        let size = viewport ?? self.size
        let source = "state text = nil\nVStack(spacing: 0, alignment: .leading) { Text(spans: text).contentTransition(\"textMorph\")\(modifiers).id(\"text\"); Spacer() }.fillWidth().fillHeight()"
        let view = LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: .light, localize: { $0 }), initialState: ["text": spans(layout)],
                            frame: CGRect(origin: .zero, size: size), trust: .app, hostTextRegistry: registry)
        self.view = view
        let screen = try XCTUnwrap(view.surface as? Screen)
        screen.frame(size, scale: 1, time: 0)
        XCTAssertNotNil(screen.type.hosted(try XCTUnwrap(view.element(id: "text"))))
        return screen
    }

    private func change(_ screen: Screen, to layout: LoomHostTextLayout, at time: Double, viewport: CGSize? = nil) {
        view?.runtime.set("text", spans(layout))
        screen.frame(viewport ?? size, scale: 1, time: time)
        XCTAssertTrue(screen.drawsRustPage, screen.fallbackReason ?? "")
        XCTAssertEqual(view?.element(id: "text").flatMap { screen.type.hosted($0) }?.text, layout.string as String)
    }

    private func words(_ count: Int, _ word: String = "word") -> String { (0..<count).map { "\(word)\($0)" }.joined(separator: " ") }

    func testKeptLettersStartWhereTheyStoodAndNewOnesFadeIn() throws {
        let screen = try open(layout("at nine"))
        change(screen, to: try layout("at about nine"), at: 1)
        screen.frame(size, scale: 1, time: 1.2)
        XCTAssertTrue(screen.drawsRustPage)
        screen.frame(size, scale: 1, time: 1.5)
        XCTAssertTrue(screen.drawsRustPage)
    }

    #if os(Linux) || os(Windows)
    func testOnlyRegisteredTextUsesTheAppLayout() throws {
        let document = try LoomCompiler.compile("state text = []\nScrollView { VStack { Text(spans: text); Spacer().frame(height: 600) } }")
        let hint = try XCTUnwrap(LoomCoreTextBackend.Label("Reply", font: .systemFont(ofSize: 24), color: red).layout(width: 200)).withFixedColors()
        let text = LoomHostText.spans(id: "hint", generation: 0, text: "Reply")
        registry.register("other", hint)
        func draw(_ retained: Bool, _ theme: LoomTheme, _ scale: Double) throws -> Data {
            if retained { registry.unregister("hint") } else { registry.register("hint", hint) }
            view = LoomView(document: document, context: LoomUIContext(theme: theme, localize: { $0 }), initialState: ["text": text],
                                frame: CGRect(origin: .zero, size: size), trust: .app, hostTextRegistry: registry)
            let screen = try XCTUnwrap(view?.surface as? Screen)
            func frame() throws -> Data { try captureData(size, scale) { screen.frame(self.size, scale: $0, time: 1) } }
            if retained {
                let missing = try frame()
                XCTAssertTrue(screen.drawsRustPage)
                registry.register("hint", hint)
                let registered = try frame()
                XCTAssertNotEqual(missing, registered)
                return registered
            }
            return try frame()
        }
        for (theme, scale) in [(LoomTheme.light, 1.0), (.dark, 1.0), (.light, 1.5), (.dark, 1.5)] {
            XCTAssertEqual(try draw(false, theme, scale), try draw(true, theme, scale))
        }
    }

    private func capture(_ screen: Screen, scale: Double, retained: Bool) throws -> Data {
        var prime = retained
        return try captureData(size, scale) { scale in
            if prime {
                prime = false
                screen.frame(self.size, scale: scale, time: 1)
            }
            screen.frame(self.size, scale: scale, time: 1)
        }
    }

    func testRetainedHostedTextsMatchFreshPages() throws {
        let gray = LoomColor(red: 0.5, green: 0.5, blue: 0.5), pale = LoomColor(red: 1, green: 0.85, blue: 0.85)
        let layouts: [LoomHostTextLayout] = [
            try XCTUnwrap(LoomCoreTextBackend.Label("12:34", font: .systemFont(ofSize: 11)).layout(width: 100)).withFixedColors(),
            try XCTUnwrap(LoomCoreTextBackend.Label("Today", font: .systemFont(ofSize: 13), color: gray).layout(width: 100)).withFixedColors(),
            try XCTUnwrap(LoomCoreTextBackend.Label(spans: [.init("Alice", font: .systemFont(ofSize: 15, weight: .bold), color: red), .init(" hello", font: .systemFont(ofSize: 15))]).layout(width: 200)).withFixedColors(),
            try XCTUnwrap(LoomCoreTextBackend.Label("First line wraps onto second", font: .systemFont(ofSize: 14)).layout(width: 110)).withFixedColors(),
            try XCTUnwrap(LoomCoreTextBackend.Label("שלום עולם", font: .systemFont(ofSize: 15)).layout(width: 200)).withFixedColors(),
            try XCTUnwrap(LoomCoreTextBackend.Label("Marked", font: .systemFont(ofSize: 14)).layout(width: 120)).withFixedColors()
                .withFills([(CGRect(x: 2, y: 12, width: 32, height: 3), red)], backgroundFills: [(CGRect(x: 0, y: 0, width: 58, height: 18), pale)]),
        ]
        let items = layouts.map { spans($0) }
        let document = try LoomCompiler.compile("state items = []\nScrollView { VStack(spacing: 4, alignment: .leading) { for s in items { Text(spans: s) } Spacer().frame(height: 600) }.padding(8) }.background(\"background\")")
        func makeScreen(_ theme: LoomTheme) throws -> Screen {
            view = LoomView(document: document, context: LoomUIContext(theme: theme, localize: { $0 }), initialState: ["items": .list(items)],
                            frame: CGRect(origin: .zero, size: size), trust: .app, hostTextRegistry: registry)
            return try XCTUnwrap(view?.surface as? Screen)
        }
        func draw(_ retained: Bool, _ theme: LoomTheme, _ scale: Double) throws -> Data {
            let screen = try makeScreen(theme)
            let data = try capture(screen, scale: scale, retained: retained)
            XCTAssertTrue(screen.drawsRustPage, "\(theme.isDark) \(scale) \(screen.fallbackReason ?? "")")
            return data
        }
        for theme in [LoomTheme.light, .dark] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                XCTAssertEqual(try draw(false, theme, scale), try draw(true, theme, scale), "\(theme.isDark) \(scale)")
            }
        }
        let firstId = try XCTUnwrap(LoomHostText.id(items[0]))
        let updated = try layout("Updated", size: 12)
        let initial = try draw(false, .dark, 2)
        let liveScreen = try makeScreen(.dark)
        var first = true
        let replaced = try captureData(size, 2) { scale in
            if first {
                first = false
                liveScreen.frame(self.size, scale: scale, time: 1)
                self.registry.register(firstId, updated)
            }
            liveScreen.frame(self.size, scale: scale, time: 2)
        }
        XCTAssertTrue(liveScreen.drawsRustPage)
        XCTAssertNotEqual(initial, replaced)
        XCTAssertEqual(replaced, try draw(false, .dark, 2))
    }

    func testRustDrawsLinksSpoilersEmojiAndPlainFallbacks() throws {
        let f = LoomFont.systemFont(ofSize: 15), gray = LoomColor(red: 0.5, green: 0.5, blue: 0.5), blue = LoomColor(red: 0, green: 0.3, blue: 1, alpha: 1)
        let doc = try LoomCompiler.compile("state text = []\nScrollView { VStack(alignment: .leading) { Text(spans: text).selectable().contentTransition(\"textMorph\").id(\"t\").onTextAction { emit(\"act\", phase, id) }; Spacer().frame(height: 600) }.padding(8) }.background(\"background\").onLink { emit(\"link\", url) }")
        var emits: [String] = []
        func show(_ item: LoomHostTextLayout, retained: Bool = true) throws -> (Data, Screen) {
            emits = []
            let v = LoomView(document: doc, context: LoomUIContext(theme: .light, localize: { $0 }), initialState: ["text": spans(item)], frame: CGRect(origin: .zero, size: size), trust: .app, hostTextRegistry: registry)
            v.onEmit = { emits.append(([$0] + $1.map(\.text)).joined(separator: " ")) }
            view = v
            let s = try XCTUnwrap(v.surface as? Screen)
            let data = try capture(s, scale: 1, retained: retained)
            XCTAssertTrue(s.drawsRustPage, s.fallbackReason ?? "")
            return (data, s)
        }
        let linked = try XCTUnwrap(LoomCoreTextBackend.Label(spans: [.init("Open ", font: f, color: .black), .init("link", font: f, color: blue, underline: true)]).layout(width: 200)).withLinks([(NSRange(location: 5, length: 4), "https://t.me")], paletteIdentity: 0).withFixedColors()
        let (linkFresh, freshScreen) = try show(linked, retained: false)
        let o = freshScreen.window(try XCTUnwrap(view?.element(id: "t"))).apply(.zero)
        let (linkRetained, linkScreen) = try show(linked)
        XCTAssertEqual(linkRetained, linkFresh)
        let lf = try XCTUnwrap(linked.embeddedRect(for: NSRange(location: 5, length: 4)))
        let lp = CGPoint(x: o.x + lf.midX, y: o.y + lf.midY)
        linkScreen.down(lp, button: 0, clicks: 1, modifiers: 0)
        linkScreen.up(lp, button: 0, clicks: 1, modifiers: 0)
        XCTAssertTrue(emits.contains("link https://t.me"), "\(emits)")
        let acted = try layout("Tap").withActions([LoomHostTextAction(rect: CGRect(x: 0, y: 0, width: 60, height: 24), id: "go")])
        let actFresh = try show(acted, retained: false).0
        let (actRetained, actScreen) = try show(acted)
        XCTAssertEqual(actRetained, actFresh)
        let ap = CGPoint(x: o.x + 10, y: o.y + 10)
        actScreen.down(ap, button: 0, clicks: 1, modifiers: 0)
        actScreen.up(ap, button: 0, clicks: 1, modifiers: 0)
        XCTAssertTrue(emits.contains("act tap go"), "\(emits)")
        func reds(_ data: Data) throws -> Int {
            let p = try XCTUnwrap(TestPNG.decode(data))
            return stride(from: 0, to: p.rgba.count, by: 4).filter { p.rgba[$0] > 200 && p.rgba[$0 + 1] < 80 && p.rgba[$0 + 2] < 80 }.count
        }
        let spBase = try XCTUnwrap(LoomCoreTextBackend.Label(spans: [.init("Hi ", font: f, color: .black), .init("SECRET", font: f, color: red)]).layout(width: 200)).withFixedColors()
        let spBox = try XCTUnwrap(spBase.embeddedRect(for: NSRange(location: 3, length: 6))), spMid = CGPoint(x: o.x + spBox.midX, y: o.y + spBox.midY)
        for spColor in [gray as LoomColor?, nil] {
            let (spData, spScreen) = try show(spBase.withSpoilers([(NSRange(location: 3, length: 6), spBox)], color: spColor))
            let pic = try XCTUnwrap(TestPNG.decode(spData))
            XCTAssertEqual(try reds(spData), 0)
            XCTAssertTrue((Int(o.x)..<Int(o.x + spBox.minX)).contains { x in (Int(o.y)..<Int(o.y + spBase.size.height)).contains { isDark(pic.rgb(x, $0)) } })
            let marked = (Int(o.x + spBox.minX)..<Int(o.x + spBox.maxX)).reduce(0) { n, x in n + (Int(o.y + spBox.minY)..<Int(o.y + spBox.maxY)).filter { pic.rgb(x, $0).r < 245 }.count }
            XCTAssertGreaterThan(marked, 0)
            XCTAssertLessThan(marked, Int(spBox.width * spBox.height) / 2)
            if spColor != nil {
                spScreen.down(spMid, button: 0, clicks: 1, modifiers: 0)
                spScreen.up(spMid, button: 0, clicks: 1, modifiers: 0)
                XCTAssertGreaterThan(try reds(try captureData(size, 1) { spScreen.frame(self.size, scale: $0, time: 2) }), 0)
                XCTAssertTrue(spScreen.drawsRustPage)
            }
        }
        var gap = LoomCoreTextBackend.Label.Span("\u{FFFC}", font: f)
        gap.spacer = LoomTextSpacer(width: 24, ascent: 14, descent: 4)
        let emBase = try XCTUnwrap(LoomCoreTextBackend.Label(spans: [.init("A", font: f, color: .black), gap, .init("B", font: f, color: .black)]).layout(width: 200)).withFixedColors()
        let emBox = try XCTUnwrap(emBase.embeddedRect(for: NSRange(location: 1, length: 1)))
        let emPic = try XCTUnwrap(TestPNG.decode(try show(emBase.withEmojis([(NSRange(location: 1, length: 1), "1", emBox)])).0))
        XCTAssertTrue((Int(o.x)..<Int(o.x + emBox.minX)).contains { x in (Int(o.y)..<Int(o.y + emBase.size.height)).contains { isDark(emPic.rgb(x, $0)) } })
        XCTAssertTrue((Int(o.x + emBox.maxX)..<Int(o.x + emBase.size.width)).contains { x in (Int(o.y)..<Int(o.y + emBase.size.height)).contains { isDark(emPic.rgb(x, $0)) } })
        XCTAssertFalse((Int(o.x + emBox.minX) + 4..<Int(o.x + emBox.maxX) - 4).contains { x in (Int(o.y)..<Int(o.y + emBase.size.height)).contains { isDark(emPic.rgb(x, $0)) } })
        let world = try layout("world"), worldFresh = try show(world, retained: false).0, base = try layout("hello")
        let mid = CGPoint(x: o.x + base.size.width / 2, y: o.y + base.size.height / 2)
        let (plainPng, screen) = try show(base)
        screen.down(mid, button: 0, clicks: 2, modifiers: 0)
        screen.up(mid, button: 0, clicks: 2, modifiers: 0)
        XCTAssertEqual(screen.selectedText, "hello")
        let rustSelected = try captureData(size, 1) { screen.frame(self.size, scale: $0, time: 2) }
        XCTAssertNotEqual(rustSelected, plainPng)
        XCTAssertTrue(screen.drawsRustPage)
        view?.runtime.set("text", spans(world))
        XCTAssertEqual(try captureData(size, 1) { screen.frame(self.size, scale: $0, time: 2.05) }, worldFresh)
        XCTAssertNil(screen.selectedText)
        XCTAssertTrue(screen.drawsRustPage)
        XCTAssertGreaterThan(try reds(show(base.withHighlight([CGRect(x: 0, y: 0, width: 20, height: 16)], color: red)).0), 50)
    }

    func testRustDrawsHostTextSelection() throws {
        let reg = LoomHostText(limit: 32, keepsTextForRegistration: true), o = CGPoint(x: 8, y: 8)
        let doc = try LoomCompiler.compile("state text = []\nScrollView { Text(spans: text).selectable().padding(8) }.frame(width: 320, height: 220).background(\"background\")")
        let one = try layout("hello selectable world", width: 240)
        let many = try layout("First selectable line wraps cleanly onto a second line for marking", width: 150)
        XCTAssertGreaterThan(many.lines.count, 1)
        func run(_ item: LoomHostTextLayout, _ multi: Bool, _ theme: LoomTheme, _ scale: Double, _ active: Bool) throws -> (plain: Data, selected: Data, cleared: Data) {
            let id = multi ? "sel/many" : "sel/one"
            let sp = LoomHostText.spans(id: id, generation: reg.register(id, item), text: item.string as String)
            let v = LoomView(document: doc, context: LoomUIContext(theme: theme, localize: { $0 }), initialState: ["text": sp], frame: CGRect(origin: .zero, size: size), trust: .app, hostTextRegistry: reg)
            view = v
            let s = try XCTUnwrap(v.surface as? Screen)
            s.painter.keyWindow = { active }
            let plain = try captureData(size, scale) { s.frame(self.size, scale: $0, time: 1) }
            if multi {
                let a = CGPoint(x: o.x + 12, y: o.y + 8), b = CGPoint(x: o.x + 90, y: o.y + item.size.height - 6)
                s.down(a, button: 0, clicks: 1, modifiers: 0)
                s.move(b, held: true)
                s.up(b, button: 0, clicks: 1, modifiers: 0)
            } else {
                let p = CGPoint(x: o.x + 20, y: o.y + item.size.height / 2)
                s.down(p, button: 0, clicks: 2, modifiers: 0)
                s.up(p, button: 0, clicks: 2, modifiers: 0)
            }
            XCTAssertFalse((s.selectedText ?? "").isEmpty)
            let selected = try captureData(size, scale) { s.frame(self.size, scale: $0, time: 2) }
            XCTAssertTrue(s.drawsRustPage, s.fallbackReason ?? "")
            s.down(CGPoint(x: 300, y: 200), button: 0, clicks: 1, modifiers: 0)
            s.up(CGPoint(x: 300, y: 200), button: 0, clicks: 1, modifiers: 0)
            let cleared = try captureData(size, scale) { s.frame(self.size, scale: $0, time: 3) }
            return (plain, selected, cleared)
        }
        for (item, multi) in [(one, false), (many, true)] {
            for theme in [LoomTheme.light, .dark] {
                for scale in [1.0, 1.5] {
                    let key = try run(item, multi, theme, scale, true), off = try run(item, multi, theme, scale, false)
                    XCTAssertNotEqual(key.selected, key.plain)
                    XCTAssertNotEqual(off.selected, off.plain)
                    XCTAssertNotEqual(key.selected, off.selected)
                    XCTAssertEqual(key.cleared, key.plain)
                    let kp = try XCTUnwrap(TestPNG.decode(key.selected)), pp = try XCTUnwrap(TestPNG.decode(key.plain)), op = try XCTUnwrap(TestPNG.decode(off.selected))
                    var tinted = 0, gray = 0
                    for y in Int(o.y * scale)..<Int((o.y + item.size.height) * scale) {
                        for x in Int(o.x * scale)..<Int((o.x + item.size.width) * scale) {
                            let c = kp.rgb(x, y), p = pp.rgb(x, y), g = op.rgb(x, y)
                            if c != p && c.b > c.r + 10 { tinted += 1 }
                            if g != p && abs(g.r - g.g) <= 2 && abs(g.g - g.b) <= 2 { gray += 1 }
                        }
                    }
                    XCTAssertGreaterThan(tinted, multi ? 80 : 30)
                    XCTAssertGreaterThan(gray, multi ? 80 : 30)
                }
            }
        }
    }

    func testLazyListDeliversAllVisibleHostTextsAndRests() throws {
        let reg = LoomHostText(limit: 128, keepsTextForRegistration: true), window = TestRenderWindow()
        let doc = try LoomCompiler.compile("state rows = []\nScrollView { List(spacing: 2) { for row in rows key row.id { Text(spans: row.text) } } }.frame(width: 320, height: 520).background(\"background\")")
        let rows: [Value] = try (0..<60).map { i in
            let tall = i == 0 || i % 7 == 0
            let item = try layout(tall ? "Row \(i) " + words(18, "tall") : "Row \(i)", size: tall ? 18 : 10, width: 300)
            let id = "lazy/row.\(i)"
            return .record(["id": .int(i), "text": LoomHostText.spans(id: id, generation: reg.register(id, item), text: tall ? "x" : "x\nx\nx\nx")])
        }
        func draw(_ retained: Bool) throws -> (Data, Screen) {
            let v = LoomView(document: doc, context: LoomUIContext(theme: .light, localize: { $0 }), initialState: ["rows": .list(rows)], frame: CGRect(origin: .zero, size: size), trust: .app, hostTextRegistry: reg)
            view = v
            let s = try XCTUnwrap(v.surface as? Screen)
            let data = try window.perform { try self.capture(s, scale: 1, retained: retained) }
            XCTAssertTrue(s.drawsRustPage, s.fallbackReason ?? "")
            return (data, s)
        }
        let (freshPng, _) = try draw(false)
        let (retainedPng, screen) = try draw(true)
        XCTAssertEqual(retainedPng, freshPng)
        window.redraws = 0
        _ = try window.perform { try captureData(size, 1) { screen.frame(self.size, scale: $0, time: 2) } }
        XCTAssertEqual(window.redraws, 0)
        XCTAssertTrue(screen.drawsRustPage)
    }
    #endif

    func testEveryStyledPieceGivesItsOwnLetters() throws {
        func styled(_ name: String, _ rest: String = " сказал: да") throws -> LoomHostTextLayout {
            let spans = [LoomCoreTextBackend.Label.Span(name, font: .systemFont(ofSize: 20, weight: .bold), color: red), LoomCoreTextBackend.Label.Span(rest, font: .systemFont(ofSize: 20), color: .black)]
            return try XCTUnwrap(LoomCoreTextBackend.Label(spans: spans).layout(width: 90)).withFixedColors()
        }
        let screen = try open(styled("Ira"))
        let next = try styled("Irina")
        XCTAssertGreaterThan(next.lines.count, 1)
        change(screen, to: next, at: 1)
        change(screen, to: try styled("שלום", "!"), at: 2)
    }

    func testAnInterruptedMorphGoesOnFromTheShownLetters() throws {
        let screen = try open(layout("Follow"), ".frame(width: 200)")
        change(screen, to: try layout("Following"), at: 1)
        change(screen, to: try layout("Follow"), at: 1.15)
    }

    func testOneChangedWordOfALongMessageLeavesTheRestInPlace() throws {
        let head = words(70), tail = words(70, "tail"), string = "\(head) new \(tail)"
        let screen = try open(layout("\(head) old \(tail)", size: 10, width: 280))
        let next = try layout(string, size: 10, width: 280)
        XCTAssertGreaterThan(next.lines.count, 10)
        change(screen, to: next, at: 1)
        screen.frame(size, scale: 1, time: 1.6)
        XCTAssertTrue(screen.drawsRustPage)
    }

    func testALongMessageThatIsReplacedChangesLineByLine() throws {
        let screen = try open(layout(words(130), size: 10, width: 280))
        change(screen, to: try layout(words(130, "other"), size: 10, width: 280), at: 1)
        screen.frame(size, scale: 1, time: 1.13)
        XCTAssertTrue(screen.drawsRustPage)
    }

    func testAShortenedExcerptKeepsItsLettersAndItsEllipsis() throws {
        let rest = " title of a message " + words(200)
        let screen = try open(layout("A long" + rest, width: 150, lineLimit: 1))
        change(screen, to: try layout("Another long" + rest, width: 150, lineLimit: 1), at: 1)
        screen.frame(size, scale: 1, time: 1.6)
        XCTAssertTrue(screen.drawsRustPage)
    }

    func testBoxesThatTheMacDoesNotSplitChangeAtOnce() throws {
        let first = NSRange(location: 0, length: 2), box = CGRect(x: 0, y: 0, width: 20, height: 20), old = try layout("at nine"), new = try layout("at about nine")
        for (from, to) in [(old.withSpoilers([(first, box)], color: .black), new), (old, new.withSpoilers([(first, box)], color: .black)), (old, new.withEmojis([(first, "1", box)]))] {
            let screen = try open(from)
            change(screen, to: to, at: 1)
        }
        let lines = try XCTUnwrap(label("at nine").hostLayout(lines: old.lines, origins: old.origins, size: old.size, lineHeight: old.lineHeight, paletteIdentity: 0, lineFills: [[(box, red)]]))
        XCTAssertEqual([old, lines, old.withHighlight([box], color: red), old.withFills([(box, red)])].map(\.splitsLetters), [true, false, false, true])
    }

    func testReducedMotionAndANewLayoutOfTheSameTextDoNotMorph() throws {
        let previous = LoomStandardLibrary.reduceMotionOverride
        defer { LoomStandardLibrary.reduceMotionOverride = previous }
        let screen = try open(layout("at nine"))
        change(screen, to: try layout("at nine", size: 22), at: 1)
        change(screen, to: try layout("at about nine"), at: 2)
        change(screen, to: try layout("at about nine"), at: 2.1)
        LoomStandardLibrary.reduceMotionOverride = true
        change(screen, to: try layout("at nine"), at: 3)
    }

    private func picture(from old: LoomHostTextLayout, to new: LoomHostTextLayout, at time: Double) throws -> TestPNG.Picture {
        let size = CGSize(width: 200, height: 120)
        let screen = try open(old, viewport: size)
        screen.paintsBackground = true
        screen.background = screen.type.palette.ink(.token("background"), "background")
        var first = true
        let data = try paintedData(size) { scale in
            if first {
                first = false
                screen.frame(size, scale: scale, time: 0)
                self.change(screen, to: new, at: 1, viewport: size)
            }
            screen.frame(size, scale: scale, time: time)
        }
        return try XCTUnwrap(TestPNG.decode(data))
    }

    private func columns(_ picture: TestPNG.Picture) -> [Int] { (0..<picture.width).filter { x in (0..<picture.height).contains { isDark(picture.rgb(x, $0)) } } }
    private func rows(_ picture: TestPNG.Picture) -> [Int] { (0..<picture.height).filter { y in (0..<picture.width).contains { isDark(picture.rgb($0, y)) } } }
    private func isDark(_ color: (r: Int, g: Int, b: Int)) -> Bool { color.r < 100 && color.g < 100 && color.b < 100 }

    func testAMessageIsDrawnOnItsWayToItsNewWords() throws {
        let old = try layout("at nine"), new = try layout("at about nine")
        func end(_ from: LoomHostTextLayout, _ to: LoomHostTextLayout, at time: Double) throws -> Int { try XCTUnwrap(columns(picture(from: from, to: to, at: time)).last) }
        let before = try end(new, old, at: 3), after = try end(old, new, at: 3)
        XCTAssertGreaterThan(after, before + 30)
        XCTAssertLessThanOrEqual(abs(try end(old, new, at: 1) - before), 1)
        let middle = try end(old, new, at: 1.04)
        XCTAssertGreaterThan(middle, before + 3)
        XCTAssertLessThan(middle, after - 3)
    }

    func testAMarkUnderTheOldTextFadesAway() throws {
        let old = try layout("at nine").withFills([(CGRect(x: 0, y: 2, width: 40, height: 3), red)]), new = try layout("at about nine")
        func reds(at time: Double) throws -> Int {
            let picture = try picture(from: old, to: new, at: time)
            return stride(from: 0, to: picture.rgba.count, by: 4).filter { picture.rgba[$0] > 200 && picture.rgba[$0 + 1] < 80 && picture.rgba[$0 + 2] < 80 }.count
        }
        XCTAssertGreaterThan(try reds(at: 1), 80)
        XCTAssertEqual(try reds(at: 3), 0)
    }

    func testLeavingLinesAreCutAtTheNewFrame() throws {
        let old = try layout("one two three", width: 50), new = try layout("one"), rows = rows(try picture(from: old, to: new, at: 1))
        XCTAssertGreaterThan(old.lines.count, 1)
        XCTAssertFalse(rows.isEmpty)
        XCTAssertLessThan(try XCTUnwrap(rows.last), Int(new.size.height.rounded(.up)))
    }
}
